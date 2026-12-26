//! `OpcoesDoRevit::marcar`: "Veio do Revit" em tudo o que a aplicação cria e "A CONFERIR: <motivo>" só no que
//! tem suspeita, da conversão ou da leitura do `.rvt`. As marcas são etiquetas do projeto: aqui se confere o
//! projeto depois de aplicar. O IFC comum sem marca nenhuma também é provado em `conversao_congelada.rs`.

mod comum;

use std::collections::BTreeSet;

use comum::aplicar_em_memoria;
use comum::eixo::{
    Folha, MalhaTeste, ParedeTeste, Uso, VaoTeste, avisos, guid_da_janela_da_malha, guid_da_parede,
    guid_do_vao_em_malha, ifc_de_paredes,
};
use leitor_ifc::{
    Conversao, ObjetoAConferir, OpcoesConversao, OpcoesDoRevit, SuspeitaDoRevit, converter_bytes,
};
use modelo::{
    ETIQUETA_VEIO_DO_REVIT, Etiqueta, Fase, Id, IdQualquer, Laje, MotivoAConferir, Nivel,
    ObjetoMalha, PREFIXO_A_CONFERIR, Parede, PerfilPilar, Pilar, PontoPlanta, Projeto, Viga,
};

use MotivoAConferir::{
    AlturaOuEspessura, Comprimento, FormaEmCaixa, PeitorilSimplificado, PontaSimplificada,
    SemDesenhoSalvo,
};

fn converter(
    paredes: &[ParedeTeste],
    revit: OpcoesDoRevit,
    suspeitas: &[SuspeitaDoRevit],
) -> Conversao {
    let oc = OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        revit,
        suspeitas_do_revit: suspeitas.to_vec(),
        ..OpcoesConversao::default()
    };
    converter_bytes(ifc_de_paredes(paredes), &comum::opcoes(false), &oc).expect("converter")
}

/// Sem a regra do pé-direito, que tem a marca dela no pavimento e nos ambientes (`niveis_do_revit.rs`).
fn ligadas() -> OpcoesDoRevit {
    OpcoesDoRevit {
        pe_direito_na_faixa: false,
        ..OpcoesDoRevit::ligadas()
    }
}

fn do_revit(paredes: &[ParedeTeste], suspeitas: &[SuspeitaDoRevit]) -> Conversao {
    converter(paredes, ligadas(), suspeitas)
}

fn suspeita(guid: &str, motivo: MotivoAConferir, diferenca_mm: Option<u32>) -> SuspeitaDoRevit {
    SuspeitaDoRevit {
        global_id: guid.to_string(),
        motivo,
        diferenca_mm,
    }
}

fn aplicar(c: &Conversao) -> Projeto {
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| aplicar_em_memoria(c, tx))
        .expect("aplicar");
    projeto.validar().expect("projeto válido");
    projeto
}

fn reimportar(projeto: &mut Projeto, c: &Conversao) -> leitor_ifc::ResumoAplicacao {
    let (resumo, _) = projeto
        .transacao("reimportar", |tx| {
            c.aplicar_reimportacao(tx, &mut |b, n| comum::registrar_em_memoria(b, n))
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("reimportar");
    projeto.validar().expect("projeto válido");
    resumo
}

fn nomes(projeto: &Projeto, etiquetas: &[Id<Etiqueta>]) -> Vec<String> {
    etiquetas
        .iter()
        .map(|e| projeto.obter(*e).expect("etiqueta").nome.clone())
        .collect()
}

/// As etiquetas de todos os objetos que podem ter, com o nome da tabela.
fn etiquetas_de_todos(p: &Projeto) -> Vec<(&'static str, Vec<String>)> {
    let mut v = Vec::new();
    macro_rules! tabelas {
        ($($t:ident),*) => {$(
            v.extend(p.$t().iter().map(|(_, o)| (stringify!($t), nomes(p, &o.etiquetas))));
        )*};
    }
    tabelas!(
        niveis, ambientes, comodos, paredes, aberturas, pisos, forros, pilares, vigas, lajes,
        malhas
    );
    v
}

fn da_parede(p: &Projeto, i: usize) -> Vec<String> {
    let id = id_da_parede(p, i);
    nomes(p, &p.obter(id).expect("parede").etiquetas)
}

/// O arquivo sintético tem as paredes na ordem dos GlobalIds, e o Id delas segue o GlobalId.
fn id_da_parede(p: &Projeto, i: usize) -> Id<Parede> {
    let mut ids: Vec<_> = p.paredes().iter().map(|(id, _)| id).collect();
    ids.sort_unstable_by_key(|id| id.uuid());
    ids[i]
}

/// Parede reta de 4 m, em `y` mm.
fn reta(y: f64) -> ParedeTeste {
    ParedeTeste::caixa(0.0, 4000.0, -100.0, 100.0)
        .com_uso(Uso::NaParede("AXIS2"))
        .em(0.0, y, 0.0)
}

/// Parede de 200 mm com um degrau de `degrau` mm no fim, na camada de cima, e o trecho cheio de `cheio` mm.
fn com_degrau(cheio: f64, degrau: f64, espessura: f64) -> ParedeTeste {
    let l = cheio + degrau;
    ParedeTeste {
        contorno: vec![
            (0.0, 0.0),
            (l, 0.0),
            (l, espessura / 2.0),
            (cheio, espessura / 2.0),
            (cheio, espessura),
            (0.0, espessura),
        ],
        ..ParedeTeste::caixa(0.0, 0.0, 0.0, 0.0).com_uso(Uso::NaParede("AXIS2"))
    }
}

/// Início em corte oblíquo de 45° e fim em degrau pequeno.
fn degrau_e_corte() -> ParedeTeste {
    ParedeTeste {
        contorno: vec![
            (0.0, 0.0),
            (2880.0, 0.0),
            (2880.0, 50.0),
            (3000.0, 50.0),
            (3000.0, 200.0),
            (200.0, 200.0),
        ],
        ..ParedeTeste::caixa(0.0, 0.0, 0.0, 0.0).com_uso(Uso::NaParede("AXIS2"))
    }
}

/// Janela de peitoril 900 cujo fundo desce `queda` mm até a face de cima da parede.
fn com_janela(queda: f64) -> ParedeTeste {
    reta(0.0).com_malha(MalhaTeste::prisma(
        &[
            (-100.0, 900.0),
            (0.0, 900.0),
            (100.0, 900.0 - queda),
            (100.0, 2100.0),
            (-100.0, 2100.0),
        ],
        1000.0,
        1800.0,
        Folha::Janela,
    ))
}

/// Contorno em L: não vira parede nativa.
fn em_l(y: f64) -> ParedeTeste {
    ParedeTeste {
        contorno: vec![
            (0.0, 0.0),
            (3000.0, 0.0),
            (3000.0, 200.0),
            (200.0, 200.0),
            (200.0, 1500.0),
            (0.0, 1500.0),
        ],
        ..reta(y)
    }
}

fn motivos(c: &Conversao) -> Vec<MotivoAConferir> {
    c.a_conferir.iter().map(|a| a.motivo).collect()
}

#[test]
fn vem_desligada_e_so_o_arquivo_do_revit_marca() {
    assert!(!OpcoesConversao::default().revit.marcar);
    assert!(OpcoesConversao::default().suspeitas_do_revit.is_empty());
    assert!(OpcoesDoRevit::ligadas().marcar);

    // Com a mesma suspeita, e com ponta de risco: só marca com a opção.
    let paredes = [com_degrau(3000.0, 310.0, 400.0)];
    let suspeitas = [
        suspeita(&guid_da_parede(0), Comprimento, Some(12)),
        suspeita("", Comprimento, None),
    ];
    let sem = OpcoesDoRevit {
        marcar: false,
        ..ligadas()
    };
    for revit in [OpcoesDoRevit::default(), sem] {
        let c = converter(&paredes, revit, &suspeitas);
        assert!(!c.veio_do_revit && c.a_conferir.is_empty());
        assert_eq!((avisos(&c, "IR033"), avisos(&c, "IR034")), (0, 0));
        let p = aplicar(&c);
        assert_eq!(p.etiquetas().len(), 0, "IFC comum não cria etiqueta");
        assert!(etiquetas_de_todos(&p).iter().all(|(_, e)| e.is_empty()));
    }
    let c = do_revit(&paredes, &suspeitas);
    assert!(c.veio_do_revit);
    assert_eq!(motivos(&c), [Comprimento, PontaSimplificada]);
}

#[test]
fn tudo_o_que_entra_ganha_a_marca_de_origem_e_a_suspeita_so_onde_ha() {
    let c = do_revit(
        &[
            reta(0.0).com_vao(VaoTeste {
                centro: (2000.0, 0.0),
                medidas: (900.0, 200.0),
                z: 0.0,
                altura: 2100.0,
                folha: Folha::Porta("SINGLE_SWING_LEFT", 0.0),
            }),
            reta(3000.0),
            em_l(6000.0),
        ],
        &[],
    );
    assert_eq!((c.paredes.len(), c.aberturas.len()), (2, 1));
    assert!(c.a_conferir.is_empty(), "{:?}", c.a_conferir);
    let p = aplicar(&c);
    let todas = etiquetas_de_todos(&p);
    for tabela in ["niveis", "ambientes", "paredes", "aberturas", "malhas"] {
        assert!(todas.iter().any(|(t, _)| *t == tabela), "{tabela}");
    }
    for (tabela, e) in &todas {
        assert_eq!(e, &[ETIQUETA_VEIO_DO_REVIT], "{tabela}");
    }
    assert_eq!(p.etiquetas().len(), 1, "só a etiqueta que se usa");
    let (_, e) = p.etiquetas().iter().next().expect("etiqueta");
    assert!(!e.visivel);
}

fn pilar(nivel: Id<Nivel>) -> Pilar {
    Pilar {
        nome: "P1".into(),
        nivel,
        ambiente: None,
        material: None,
        perfil: PerfilPilar::Circular {
            centro: PontoPlanta::novo(500.0, 500.0),
            raio: 150.0,
        },
        elevacao_base: 0.0,
        altura: 2700.0,
        fase: Fase::Existente,
        etiquetas: Vec::new(),
    }
}

/// O exemplo do exportador tem cômodo, piso e forro. O pilar, a viga e a laje entram na conversão à mão.
#[test]
fn os_outros_tipos_tambem_ganham_a_marca_de_origem() {
    let (ifc, _, _, _) = comum::exportar_exemplo(0);
    let oc = OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        revit: OpcoesDoRevit::ligadas(),
        ..OpcoesConversao::default()
    };
    let mut c = converter_bytes(ifc, &comum::opcoes(false), &oc).expect("converter");
    let nivel = c.niveis[0].0;
    c.pilares.push((Id::novo(), pilar(nivel)));
    c.vigas.push((
        Id::novo(),
        Viga {
            nome: "V1".into(),
            nivel,
            ambiente: None,
            material: None,
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(3000.0, 0.0),
            largura: 150.0,
            altura: 400.0,
            elevacao_base: 2300.0,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        },
    ));
    c.lajes.push((
        Id::novo(),
        Laje {
            nome: "L1".into(),
            nivel,
            ambiente: None,
            material: None,
            contorno: [(0.0, 0.0), (3000.0, 0.0), (3000.0, 3000.0), (0.0, 3000.0)]
                .map(|(x, y)| PontoPlanta::novo(x, y))
                .to_vec(),
            aberturas: Vec::new(),
            elevacao_topo: 0.0,
            espessura: 120.0,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        },
    ));
    let p = aplicar(&c);
    let todas = etiquetas_de_todos(&p);
    let tabelas: BTreeSet<_> = todas.iter().map(|(t, _)| *t).collect();
    assert_eq!(tabelas.len(), 11, "{tabelas:?}");
    for (tabela, e) in &todas {
        assert!(e.contains(&ETIQUETA_VEIO_DO_REVIT.to_string()), "{tabela}");
    }
}

/// A malha de referência que agora vem como pilar: o pilar herda as etiquetas dela (o que a pessoa já
/// conferiu fica conferido), e nenhuma etiqueta sem uso nasce.
#[test]
fn o_nativo_no_lugar_da_malha_herda_as_marcas_dela() {
    let c = do_revit(&[em_l(0.0)], &[]);
    let mut p = aplicar(&c);
    let malha = p.malhas().iter().next().expect("referência").0;
    let id: Id<Pilar> = Id::de_uuid(malha.uuid());
    let mut segunda = c.clone();
    segunda.referencias.clear();
    segunda.pilares.push((id, pilar(c.niveis[0].0)));
    segunda.a_conferir = vec![ObjetoAConferir {
        objeto: IdQualquer::de(id),
        motivo: FormaEmCaixa,
    }];
    reimportar(&mut p, &segunda);
    assert_eq!(p.malhas().len(), 0);
    assert_eq!(
        nomes(&p, &p.obter(id).expect("pilar").etiquetas),
        [ETIQUETA_VEIO_DO_REVIT]
    );
    assert_eq!(p.etiquetas().len(), 1);
}

/// A malha entrou como caixa, e agora o elemento vem nativo. Com a forma lida, "forma em caixa" não vale mais; se
/// o nativo também é uma caixa, a marca segue a que estava na malha (sem ela, a pessoa já conferiu).
#[test]
fn o_nativo_de_forma_lida_nao_herda_a_marca_de_caixa_da_malha() {
    for (nativo_em_caixa, esperado) in [
        (false, vec![ETIQUETA_VEIO_DO_REVIT]),
        (true, vec![ETIQUETA_VEIO_DO_REVIT, FormaEmCaixa.etiqueta()]),
    ] {
        let c = do_revit(
            &[em_l(0.0)],
            &[suspeita(&guid_da_parede(0), FormaEmCaixa, None)],
        );
        let mut p = aplicar(&c);
        let (malha, o) = p.malhas().iter().next().expect("referência");
        assert_eq!(nomes(&p, &o.etiquetas).len(), 2);
        let id: Id<Pilar> = Id::de_uuid(malha.uuid());
        let mut segunda = c.clone();
        segunda.referencias.clear();
        segunda.pilares.push((id, pilar(c.niveis[0].0)));
        segunda.a_conferir = Vec::new();
        if nativo_em_caixa {
            segunda.a_conferir.push(ObjetoAConferir {
                objeto: IdQualquer::de(id),
                motivo: FormaEmCaixa,
            });
        }
        reimportar(&mut p, &segunda);
        assert_eq!(p.malhas().len(), 0);
        assert_eq!(nomes(&p, &p.obter(id).expect("pilar").etiquetas), esperado);
    }
}

#[test]
fn cada_motivo_da_leitura_marca_o_objeto_com_a_diferenca_so_no_aviso() {
    for (motivo, diferenca) in [
        (FormaEmCaixa, None),
        (AlturaOuEspessura, Some(1015)),
        (Comprimento, Some(37)),
        (SemDesenhoSalvo, None),
    ] {
        let c = do_revit(
            &[reta(0.0), reta(3000.0)],
            &[suspeita(&guid_da_parede(1), motivo, diferenca)],
        );
        assert_eq!(
            c.a_conferir,
            [ObjetoAConferir {
                objeto: IdQualquer::de(c.paredes[1].0),
                motivo,
            }]
        );
        let aviso: Vec<_> = c.avisos.iter().filter(|a| a.codigo == "IR033").collect();
        assert_eq!(aviso.len(), 1);
        assert_eq!(aviso[0].global_id.as_deref(), Some(&*guid_da_parede(1)));
        assert!(aviso[0].nome.is_some());
        assert!(aviso[0].texto.contains(motivo.explicacao()));
        match diferenca {
            Some(mm) => assert!(aviso[0].texto.contains(&format!("{mm} mm"))),
            None => assert!(!aviso[0].texto.contains("diferença de")),
        }
        assert_eq!(avisos(&c, "IR034"), 0);

        let p = aplicar(&c);
        assert_eq!(da_parede(&p, 0), [ETIQUETA_VEIO_DO_REVIT]);
        assert_eq!(
            da_parede(&p, 1),
            [ETIQUETA_VEIO_DO_REVIT, motivo.etiqueta()]
        );
    }
}

#[test]
fn a_ponta_so_marca_nas_tres_condicoes() {
    // Degrau de 300 mm (o limite) numa parede de 400: simplificada, sem marca.
    for (parede, marca) in [
        (com_degrau(3000.0, 60.0, 200.0), false),
        (com_degrau(3000.0, 300.0, 400.0), false),
        (com_degrau(3000.0, 310.0, 400.0), true),
        (com_degrau(150.0, 60.0, 200.0), true),
        (degrau_e_corte(), true),
    ] {
        let c = do_revit(&[parede], &[]);
        assert_eq!(c.paredes_simplificadas.len(), 1, "{:?}", c.avisos);
        let esperado: &[MotivoAConferir] = if marca { &[PontaSimplificada] } else { &[] };
        assert_eq!(motivos(&c), esperado, "{:?}", c.paredes_simplificadas);
        assert_eq!(avisos(&c, "IR030"), 1, "o tamanho vai no aviso");
        assert_eq!(avisos(&c, "IR033"), 0, "sem aviso repetido");
        let p = aplicar(&c);
        assert_eq!(da_parede(&p, 0).len(), 1 + usize::from(marca));
    }
}

#[test]
fn o_peitoril_so_marca_a_janela_com_queda_grande() {
    for (queda, marca) in [(46.0, false), (50.0, false), (51.0, true)] {
        let c = do_revit(&[com_janela(queda)], &[]);
        assert_eq!(c.peitoris_simplificados.len(), 1, "{:?}", c.avisos);
        let esperado: &[MotivoAConferir] = if marca { &[PeitorilSimplificado] } else { &[] };
        assert_eq!(motivos(&c), esperado, "queda de {queda}");
        let p = aplicar(&c);
        let (_, a) = p.aberturas().iter().next().expect("janela");
        assert_eq!(nomes(&p, &a.etiquetas).len(), 1 + usize::from(marca));
        assert_eq!(da_parede(&p, 0), [ETIQUETA_VEIO_DO_REVIT], "a parede não");
    }
}

#[test]
fn dois_motivos_no_mesmo_objeto_sao_duas_marcas_e_o_par_repetido_e_uma_so() {
    let guid = guid_da_parede(0);
    let c = do_revit(
        &[com_degrau(3000.0, 310.0, 400.0), reta(3000.0)],
        &[
            suspeita(&guid, SemDesenhoSalvo, None),
            suspeita(&guid, AlturaOuEspessura, None),
            suspeita(&guid, AlturaOuEspessura, Some(8)),
            suspeita(&guid, AlturaOuEspessura, Some(5)),
        ],
    );
    assert_eq!(
        motivos(&c),
        [AlturaOuEspessura, SemDesenhoSalvo, PontaSimplificada]
    );
    assert_eq!(avisos(&c, "IR033"), 2);
    assert!(
        c.avisos
            .iter()
            .any(|a| a.codigo == "IR033" && a.texto.contains("diferença de 8 mm")),
        "vale a maior: {:?}",
        c.avisos
    );
    let p = aplicar(&c);
    assert_eq!(
        da_parede(&p, 0),
        [
            ETIQUETA_VEIO_DO_REVIT,
            AlturaOuEspessura.etiqueta(),
            SemDesenhoSalvo.etiqueta(),
            PontaSimplificada.etiqueta(),
        ]
    );
    assert_eq!(p.etiquetas().len(), 4, "uma etiqueta por motivo");
}

#[test]
fn a_referencia_tambem_e_marcada_e_o_preenchedor_leva_a_marca_da_janela() {
    let c = do_revit(
        &[em_l(0.0), com_janela(40.0).em(0.0, 5000.0, 0.0)],
        &[
            suspeita(&guid_da_parede(0), AlturaOuEspessura, Some(1100)),
            suspeita(&guid_da_janela_da_malha(1, 0), FormaEmCaixa, None),
        ],
    );
    assert_eq!((c.paredes.len(), c.aberturas.len()), (1, 1));
    let p = aplicar(&c);
    let (_, malha): (Id<ObjetoMalha>, _) = p.malhas().iter().next().expect("referência");
    assert_eq!(
        nomes(&p, &malha.etiquetas),
        [ETIQUETA_VEIO_DO_REVIT, AlturaOuEspessura.etiqueta()]
    );
    let (_, janela) = p.aberturas().iter().next().expect("janela");
    assert_eq!(
        nomes(&p, &janela.etiquetas),
        [ETIQUETA_VEIO_DO_REVIT, FormaEmCaixa.etiqueta()]
    );
}

/// O Revit aponta a dúvida no vão (`IfcOpeningElement`), e a abertura leva o Id da janela: a marca é dela.
#[test]
fn a_suspeita_do_vao_marca_a_janela_que_o_preenche() {
    let (vao, janela) = (guid_do_vao_em_malha(0, 0), guid_da_janela_da_malha(0, 0));
    for (guids, quantos_avisos) in [(vec![&vao], 1), (vec![&vao, &janela], 2)] {
        let suspeitas: Vec<_> = guids
            .iter()
            .map(|g| suspeita(g, FormaEmCaixa, None))
            .collect();
        let c = do_revit(&[com_janela(40.0)], &suspeitas);
        assert_eq!((c.paredes.len(), c.aberturas.len()), (1, 1));
        assert_eq!(
            c.a_conferir,
            [ObjetoAConferir {
                objeto: IdQualquer::de(c.aberturas[0].0),
                motivo: FormaEmCaixa,
            }],
            "uma marca só"
        );
        assert_eq!(
            (avisos(&c, "IR033"), avisos(&c, "IR034")),
            (quantos_avisos, 0)
        );
        let p = aplicar(&c);
        let (_, a) = p.aberturas().iter().next().expect("janela");
        assert_eq!(
            nomes(&p, &a.etiquetas),
            [ETIQUETA_VEIO_DO_REVIT, FormaEmCaixa.etiqueta()]
        );
        assert_eq!(da_parede(&p, 0), [ETIQUETA_VEIO_DO_REVIT], "a parede não");
    }
}

/// Com outro vão recusado, a parede vai para referência e a janela também, com a forma dela: a dúvida era do
/// vão, que não entrou.
#[test]
fn a_janela_em_referencia_nao_herda_a_marca_do_vao() {
    let recesso = VaoTeste {
        centro: (3000.0, 80.0),
        medidas: (500.0, 100.0),
        z: 900.0,
        altura: 600.0,
        folha: Folha::Nenhuma,
    };
    let ifc = String::from_utf8(ifc_de_paredes(&[com_janela(40.0).com_vao(recesso)])).unwrap();
    // A janela do arquivo de teste não tem corpo: ganha o do vão dela.
    let vao = guid_do_vao_em_malha(0, 0);
    let linha_do_vao = ifc.lines().find(|l| l.contains(&vao)).expect("o vão");
    let corpo = linha_do_vao.split(',').nth(6).expect("o corpo do vão");
    let janela = guid_da_janela_da_malha(0, 0);
    let linha = ifc.lines().find(|l| l.contains(&janela)).expect("a janela");
    let mut campos: Vec<&str> = linha.split(',').collect();
    campos[6] = corpo;
    let ifc = ifc.replace(linha, &campos.join(","));
    let oc = OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        revit: OpcoesDoRevit::ligadas(),
        suspeitas_do_revit: vec![suspeita(&vao, FormaEmCaixa, None)],
        ..OpcoesConversao::default()
    };
    let c = converter_bytes(ifc, &comum::opcoes(false), &oc).expect("converter");
    assert_eq!((c.paredes.len(), c.aberturas.len()), (0, 0));
    assert!(
        c.referencias.iter().any(|r| r.global_id == janela),
        "a janela entrou em referência: {:?}",
        c.avisos
    );
    assert!(c.a_conferir.is_empty(), "{:?}", c.a_conferir);
    assert_eq!((avisos(&c, "IR033"), avisos(&c, "IR034")), (0, 1));
}

#[test]
fn global_id_vazio_ou_desconhecido_so_conta_no_aviso() {
    let c = do_revit(
        &[reta(0.0)],
        &[
            suspeita("", FormaEmCaixa, None),
            suspeita("  ", FormaEmCaixa, None),
            suspeita("1NaoExisteNoArquivo000", FormaEmCaixa, None),
            suspeita("1NaoExisteNoArquivo000", Comprimento, Some(9)),
            suspeita("não é um GlobalId", SemDesenhoSalvo, None),
            suspeita(&guid_da_parede(0), Comprimento, Some(9)),
        ],
    );
    assert_eq!(motivos(&c), [Comprimento]);
    let aviso: Vec<_> = c.avisos.iter().filter(|a| a.codigo == "IR034").collect();
    assert_eq!(aviso.len(), 1);
    assert!(
        aviso[0].texto.contains("2 sem GlobalId")
            && aviso[0].texto.contains("2 de elemento que não entrou"),
        "{}",
        aviso[0].texto
    );
    aplicar(&c);
}

#[test]
fn arquivo_sem_parede_nenhuma_nao_derruba() {
    let c = do_revit(&[], &[suspeita(&guid_da_parede(0), FormaEmCaixa, None)]);
    assert!(c.a_conferir.is_empty());
    assert_eq!(avisos(&c, "IR034"), 1);
    aplicar(&c);
}

/// O GlobalId repetido no arquivo não diz qual das duas paredes é a suspeita: as duas entram na lista.
#[test]
fn global_id_repetido_marca_todos_os_que_o_tem() {
    let ifc = String::from_utf8(ifc_de_paredes(&[reta(0.0), reta(3000.0)])).expect("texto");
    let ifc = ifc.replace(&guid_da_parede(1), &guid_da_parede(0));
    let oc = OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        revit: OpcoesDoRevit::ligadas(),
        suspeitas_do_revit: vec![suspeita(&guid_da_parede(0), Comprimento, None)],
        ..OpcoesConversao::default()
    };
    let c = converter_bytes(ifc, &comum::opcoes(false), &oc).expect("converter");
    assert_eq!(avisos(&c, "IR004"), 1);
    assert_eq!(motivos(&c), [Comprimento, Comprimento]);
    assert_eq!(avisos(&c, "IR033"), 1);
}

#[test]
fn as_marcas_ficam_depois_de_gravar_e_ler_o_projeto() {
    let c = do_revit(
        &[reta(0.0)],
        &[suspeita(&guid_da_parede(0), Comprimento, Some(37))],
    );
    let p = aplicar(&c);
    let volta: Projeto =
        serde_json::from_str(&serde_json::to_string(&p).expect("gravar")).expect("ler");
    assert_eq!(etiquetas_de_todos(&volta), etiquetas_de_todos(&p));
    assert_eq!(da_parede(&volta, 0).len(), 2);
}

/// Trazer de novo: o que está no projeto fica com as etiquetas dele. A marca que a pessoa tirou não volta, a
/// que ela não tirou não repete, e a prévia não conta isso como mudança. O objeto que entra agora vem marcado, e
/// a parede que mudou no arquivo é marcada de novo (os limites estão em `trazer_de_novo.rs`).
#[test]
fn trazer_de_novo_nao_devolve_a_marca_que_a_pessoa_tirou() {
    let suspeitas = [
        suspeita(&guid_da_parede(0), Comprimento, Some(37)),
        suspeita(&guid_da_parede(1), Comprimento, Some(40)),
        suspeita(&guid_da_parede(2), Comprimento, Some(41)),
    ];
    let primeira = do_revit(&[reta(0.0), reta(3000.0)], &suspeitas);
    let mut p = aplicar(&primeira);
    let conferida = id_da_parede(&p, 0);
    let marca = p
        .etiquetas()
        .iter()
        .find(|(_, e)| e.nome == Comprimento.etiqueta())
        .expect("marca")
        .0;
    p.transacao("conferido", |tx| {
        tx.alterar(conferida, |w| w.etiquetas.retain(|e| *e != marca))
    })
    .expect("tirar a marca");

    assert!(primeira.comparar(&p).nada_a_aplicar());
    let antes = p.clone();
    let resumo = reimportar(&mut p, &primeira);
    assert_eq!(resumo.atualizados, 0);
    assert_eq!(p, antes, "nada mudou, nem etiqueta nova");

    // A parede conferida muda no arquivo (fica mais alta) e uma terceira aparece.
    let mais_alta = ParedeTeste {
        altura: 3000.0,
        ..reta(0.0)
    };
    let segunda = do_revit(&[mais_alta, reta(3000.0), reta(6000.0)], &suspeitas);
    let resumo = reimportar(&mut p, &segunda);
    assert_eq!(resumo.atualizados, 1);
    assert_eq!(p.obter(conferida).expect("parede").altura, 3000.0);
    let marcada = [ETIQUETA_VEIO_DO_REVIT, Comprimento.etiqueta()];
    assert_eq!(da_parede(&p, 0), marcada, "a medida conferida era outra");
    assert_eq!(da_parede(&p, 1), marcada);
    assert_eq!(da_parede(&p, 2), marcada);
    let a_conferir = p
        .etiquetas()
        .iter()
        .filter(|(_, e)| e.nome.starts_with(PREFIXO_A_CONFERIR))
        .count();
    assert_eq!(a_conferir, 1, "a etiqueta é reaproveitada pelo nome");
}

#[test]
fn escolher_niveis_tira_da_lista_o_que_ficou_de_fora() {
    let c = do_revit(
        &[reta(0.0)],
        &[suspeita(&guid_da_parede(0), Comprimento, None)],
    );
    let todos: Vec<_> = c.niveis.iter().map(|(id, _)| *id).collect();
    assert_eq!(c.so_niveis(&todos).a_conferir, c.a_conferir);
    let vazia = c.so_niveis(&[]);
    assert!(vazia.a_conferir.is_empty());
    aplicar(&vazia);
}
