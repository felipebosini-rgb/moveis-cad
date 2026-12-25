//! Núcleo comum dos cadernos (M5a): o caderno da arquitetura e o da marcenaria no mesmo projeto não se
//! enxergam. Cada um regera, edita, preserva e exporta só as suas pranchas; a prancha do outro é como uma
//! prancha feita à mão. A arquitetura continua igual (os testes de ouro do D7 são a trava dela).

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use std::collections::BTreeMap;

use cad2d::caderno::{
    CAMPO_ORIGEM_CADERNO, CarimboPlanejado, ETIQUETA_EDITADO, ETIQUETA_GERADO,
    ErroExportacaoCaderno, OpcoesDoCaderno, PlanoDoCaderno, PranchaPlanejada, TipoDeCaderno,
    TipoDePendencia, VistaPlanejada, aplicar, aplicar_caderno, caderno_da_prancha,
    e_campo_interno_do_caderno, exportar_pdf_do_caderno, gerar, marcar_editada_na_transacao,
    marcar_prancha_editada, pendencias, pendencias_do_caderno, pranchas_editadas_do_caderno,
    projeto_com_selo_da_exportacao, selo_da_prancha_na_exportacao,
};
use cad2d::prancha::{OpcoesDaPrancha, PacoteDoCarimbo};
use cad2d::saida::pdf::OpcoesDoPdf;
use cad2d::vistas::EtiquetasDeComodo;
use modelo::{
    Bloco, Carimbo, DefinicaoDeVista, Desenho2D, Entidade2D, EscalaDaVista, Folha, Forma2D,
    FormatoDaPrancha, Historico, Id, Janela, MargensDaPrancha, ModeloDoCarimbo, Movel, Prancha,
    Projeto, Propriedades, Texto, TipoDaVista, Uuid,
};

/// Chave da origem da prancha da marcenaria.
const CAMPO_ORIGEM_CADERNO_MOVEIS: &str = "ORIGEM_CADERNO_MOVEIS";

/// Foto de uma prancha: o objeto dela, o desenho, e as vistas que o desenho mostra (cada uma inteira).
#[derive(Debug, PartialEq)]
struct Foto {
    prancha: String,
    desenho: String,
    vistas: Vec<(Id<DefinicaoDeVista>, String)>,
}

fn json<T: serde::Serialize>(valor: &T) -> String {
    serde_json::to_string(valor).expect("serializar")
}

fn vistas_da_prancha(projeto: &Projeto, id: Id<Prancha>) -> Vec<Id<DefinicaoDeVista>> {
    let Some((_, des)) = projeto.vista().desenho_da_prancha(id) else {
        return Vec::new();
    };
    des.documento
        .folhas
        .iter()
        .flat_map(|f| f.entidades.iter())
        .filter_map(|e| match &e.forma {
            Forma2D::Janela(j) => j.vista,
            _ => None,
        })
        .collect()
}

fn foto(projeto: &Projeto, id: Id<Prancha>) -> Foto {
    let p = projeto.obter(id).expect("prancha existe");
    let (_, des) = projeto
        .vista()
        .desenho_da_prancha(id)
        .expect("desenho da prancha");
    let vistas = vistas_da_prancha(projeto, id)
        .into_iter()
        .map(|v| (v, json(projeto.vistas().obter(v).expect("vista existe"))))
        .collect();
    Foto {
        prancha: json(p),
        desenho: json(des),
        vistas,
    }
}

/// As fotos de todas as pranchas de um caderno, pelo id.
fn fotos(projeto: &Projeto, tipo: TipoDeCaderno) -> BTreeMap<Id<Prancha>, Foto> {
    projeto
        .pranchas()
        .iter()
        .filter(|(_, p)| caderno_da_prancha(&p.carimbo) == Some(tipo))
        .map(|(id, _)| (id, foto(projeto, id)))
        .collect()
}

fn ids_do_caderno(projeto: &Projeto, tipo: TipoDeCaderno) -> Vec<Id<Prancha>> {
    fotos(projeto, tipo).into_keys().collect()
}

/// Dois móveis de mesmo nome (`Armário`): o da casa e um cópia dele, em outro lugar da planta.
fn dois_armarios(projeto: &mut Projeto) -> [Id<Movel>; 2] {
    let (id_original, original) = projeto
        .moveis()
        .iter()
        .find(|(_, m)| m.nome == "Armário")
        .map(|(id, m)| (id, m.clone()))
        .expect("a casa tem um Armário");
    let mut segundo = original;
    segundo.posicao = modelo::Transformacao::translacao(9000.0, 9000.0, 0.0);
    let (id_segundo, _) = projeto
        .transacao("segundo armário de teste", |tx| Ok(tx.inserir(segundo)))
        .expect("inserir o segundo armário");
    [id_original, id_segundo]
}

/// O plano da marcenaria, feito à mão: uma prancha por nome, cada uma com a vista de um dos móveis.
/// Os campos do carimbo e o registro deles seguem o que o M5b vai gravar (a arquitetura faz igual).
fn plano_marcenaria(nomes: &[&str], moveis: &[Id<Movel>]) -> PlanoDoCaderno {
    plano_marcenaria_com_campos(nomes, moveis, "Marcenaria de Teste", "Projeto Executivo")
}

/// Como [`plano_marcenaria`], com o ESCRITORIO e a FASE que o plano leva ao carimbo.
fn plano_marcenaria_com_campos(
    nomes: &[&str],
    moveis: &[Id<Movel>],
    escritorio: &str,
    fase: &str,
) -> PlanoDoCaderno {
    let folha = FormatoDaPrancha::A3_PAISAGEM;
    let margens = MargensDaPrancha::nbr_10068(&folha);
    let mut campos: BTreeMap<String, String> = BTreeMap::new();
    campos.insert("ESCRITORIO".to_owned(), escritorio.to_owned());
    campos.insert("FASE".to_owned(), fase.to_owned());
    let mut campos_da_prancha = campos.clone();
    campos_da_prancha.insert(
        TipoDeCaderno::Marcenaria.campo_registro().to_owned(),
        json(&campos),
    );
    let vistas = moveis
        .iter()
        .map(|m| VistaPlanejada {
            definicao: DefinicaoDeVista::nova(
                "Armário",
                EscalaDaVista::nova(50).expect("escala 1:50"),
                TipoDaVista::Detalhe { movel: *m },
            ),
            etiquetas: EtiquetasDeComodo::Ambiente,
        })
        .collect();
    let pranchas = nomes
        .iter()
        .enumerate()
        .map(|(i, nome)| PranchaPlanejada {
            nome: (*nome).to_owned(),
            numero: i as u32 + 1,
            formato: folha,
            margens,
            carimbo: Carimbo {
                modelo: ModeloDoCarimbo::AxiordosPadrao,
                campos: campos_da_prancha.clone(),
                ..Carimbo::default()
            },
            vistas_indices: vec![i],
            incluir_quadros: false,
            em_linhas: false,
        })
        .collect();
    PlanoDoCaderno {
        vistas,
        pranchas,
        pendencias: Vec::new(),
        tem_carimbo_conferir: false,
        carimbo: CarimboPlanejado {
            pacote: PacoteDoCarimbo {
                bloco: Bloco::novo("MARCENARIA TESTE"),
                dependencias: Vec::new(),
                camadas: Vec::new(),
                tipos_linha: Vec::new(),
                estilos_texto: Vec::new(),
            },
            campos,
            de_arquitetura: false,
        },
        avisos: Vec::new(),
    }
}

fn aplicar_arquitetura(projeto: &mut Projeto) -> Vec<Id<Prancha>> {
    let plano = gerar(projeto, &OpcoesDoCaderno::default());
    aplicar(projeto, &plano)
        .expect("aplicar a arquitetura")
        .pranchas_criadas
}

fn aplicar_marcenaria(projeto: &mut Projeto, plano: &PlanoDoCaderno) -> Vec<Id<Prancha>> {
    aplicar_caderno(
        projeto,
        TipoDeCaderno::Marcenaria,
        plano,
        |_, _| Vec::new(),
        (0.0, 0.0),
    )
    .expect("aplicar a marcenaria")
    .0
    .pranchas_criadas
}

/// Gerar um caderno depois do outro, com uma prancha editada de cada lado: o caderno que não foi
/// gerado fica igual, objeto por objeto (prancha, desenho e vistas), nas duas ordens.
#[test]
fn gerar_um_caderno_nao_muda_o_outro_em_nenhuma_ordem() {
    for arquitetura_primeiro in [true, false] {
        let mut casa = casa_d7::montar_casa_d7_completa();
        let moveis = dois_armarios(&mut casa.projeto);
        let plano_mar = plano_marcenaria(&["Armário A", "Armário B"], &moveis);
        let projeto = &mut casa.projeto;

        let (primeiro, segundo) = if arquitetura_primeiro {
            (TipoDeCaderno::Arquitetura, TipoDeCaderno::Marcenaria)
        } else {
            (TipoDeCaderno::Marcenaria, TipoDeCaderno::Arquitetura)
        };
        let gera = |projeto: &mut Projeto, tipo: TipoDeCaderno| match tipo {
            TipoDeCaderno::Arquitetura => {
                aplicar_arquitetura(projeto);
            }
            TipoDeCaderno::Marcenaria => {
                aplicar_marcenaria(projeto, &plano_mar);
            }
        };

        gera(projeto, primeiro);
        let ids_primeiro = ids_do_caderno(projeto, primeiro);
        assert!(
            !ids_primeiro.is_empty(),
            "o primeiro caderno gerou pranchas"
        );
        marcar_prancha_editada(projeto, ids_primeiro[0]).expect("marcar editada");
        let antes = fotos(projeto, primeiro);

        gera(projeto, segundo);
        assert_eq!(
            fotos(projeto, primeiro),
            antes,
            "gerar o segundo não muda o primeiro"
        );
        let ids_segundo = ids_do_caderno(projeto, segundo);
        marcar_prancha_editada(projeto, ids_segundo[0]).expect("marcar editada do segundo");
        let antes_segundo = fotos(projeto, segundo);

        // Regerar cada um, com a prancha editada de cada lado: o outro e a editada ficam como estavam.
        gera(projeto, primeiro);
        assert_eq!(
            fotos(projeto, segundo),
            antes_segundo,
            "regerar o primeiro não muda o segundo"
        );
        assert_eq!(
            fotos(projeto, primeiro).get(&ids_primeiro[0]),
            antes.get(&ids_primeiro[0]),
            "regerar o primeiro preserva a prancha editada dele"
        );
        gera(projeto, segundo);
        assert_eq!(
            fotos(projeto, primeiro).get(&ids_primeiro[0]),
            antes.get(&ids_primeiro[0]),
            "regerar o segundo não muda a prancha editada do primeiro"
        );
        assert_eq!(
            fotos(projeto, segundo).get(&ids_segundo[0]),
            antes_segundo.get(&ids_segundo[0]),
            "regerar o segundo preserva a prancha editada dele"
        );
    }
}

/// Prancha de marcenaria editada é preservada ao regerar; a não editada é substituída com o mesmo id; um
/// campo do carimbo mudado à mão vai para a prancha nova.
#[test]
fn regerar_a_marcenaria_preserva_a_editada_e_leva_o_campo_mudado_a_mao() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let moveis = dois_armarios(&mut casa.projeto);
    let plano = plano_marcenaria(&["Armário A", "Armário B"], &moveis);
    let projeto = &mut casa.projeto;
    let criadas = aplicar_marcenaria(projeto, &plano);
    let (editada, nao_editada) = (criadas[0], criadas[1]);

    marcar_prancha_editada(projeto, editada).expect("marcar editada");
    projeto
        .transacao("mudar à mão", |tx| {
            tx.alterar(nao_editada, |p: &mut Prancha| {
                p.carimbo.campos.insert(
                    "ESCRITORIO".to_owned(),
                    "Escritório mudado à mão".to_owned(),
                );
            })
        })
        .expect("editar o carimbo");
    let antes_da_editada = foto(projeto, editada);

    let res = aplicar_caderno(
        projeto,
        TipoDeCaderno::Marcenaria,
        &plano,
        |_, _| Vec::new(),
        (0.0, 0.0),
    )
    .expect("regerar a marcenaria")
    .0;

    assert!(
        res.pranchas_preservadas.contains(&editada),
        "a editada é preservada"
    );
    assert!(
        !res.pranchas_preservadas.contains(&nao_editada),
        "a não editada sai"
    );
    assert!(
        res.pranchas_criadas.contains(&nao_editada),
        "a não editada volta com o mesmo id"
    );
    assert_eq!(
        foto(projeto, editada),
        antes_da_editada,
        "a prancha editada fica igual"
    );
    let nova = projeto.obter(nao_editada).expect("prancha substituída");
    assert_eq!(
        nova.carimbo.campos.get("ESCRITORIO").map(String::as_str),
        Some("Escritório mudado à mão"),
        "o campo mudado à mão vai para a prancha nova"
    );
    assert_eq!(
        nova.carimbo.campos.get(CAMPO_ORIGEM_CADERNO_MOVEIS),
        Some(&ETIQUETA_GERADO.to_owned()),
        "a prancha nova é do caderno dos móveis"
    );
}

/// Um nome de prancha igual nos dois cadernos não cruza nada: nenhum sai, nenhum leva o id do outro.
#[test]
fn nome_de_prancha_igual_nos_dois_cadernos_nao_cruza() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let moveis = dois_armarios(&mut casa.projeto);
    let projeto = &mut casa.projeto;
    let ids_arq = aplicar_arquitetura(projeto);
    let nome_arq = projeto.obter(ids_arq[0]).expect("prancha").nome.clone();
    let antes_arq = fotos(projeto, TipoDeCaderno::Arquitetura);

    let plano = plano_marcenaria(&[nome_arq.as_str()], &moveis[..1]);
    let ids_mar = aplicar_marcenaria(projeto, &plano);
    assert_eq!(ids_mar.len(), 1);
    assert!(
        !ids_arq.contains(&ids_mar[0]),
        "a marcenaria não herda o id da arquitetura"
    );
    assert_eq!(
        fotos(projeto, TipoDeCaderno::Arquitetura),
        antes_arq,
        "a arquitetura não muda com a marcenaria de mesmo nome"
    );
    let antes_mar = fotos(projeto, TipoDeCaderno::Marcenaria);

    // Regerar a arquitetura deixa a marcenaria igual, e regerar a marcenaria deixa a arquitetura igual.
    let plano_arq = gerar(projeto, &OpcoesDoCaderno::default());
    aplicar(projeto, &plano_arq).expect("regerar a arquitetura");
    assert_eq!(fotos(projeto, TipoDeCaderno::Marcenaria), antes_mar);
    aplicar_marcenaria(projeto, &plano);
    assert_eq!(fotos(projeto, TipoDeCaderno::Marcenaria).len(), 1);
}

/// Pendência de arquitetura (cômodo sem piso na casa-teste) recusa o PDF final da arquitetura e não o da
/// marcenaria; o selo CONFERIR só aparece nas pranchas de arquitetura.
#[test]
fn pendencia_da_arquitetura_nao_trava_o_pdf_da_marcenaria_e_o_selo_e_so_dela() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let moveis = dois_armarios(&mut casa.projeto);
    let projeto = &mut casa.projeto;
    let ids_arq = aplicar_arquitetura(projeto);
    let plano = plano_marcenaria(&["Armário A", "Armário B"], &moveis);
    let ids_mar = aplicar_marcenaria(projeto, &plano);
    let projeto: &Projeto = projeto;

    assert!(
        !pendencias_do_caderno(projeto, TipoDeCaderno::Arquitetura).is_empty(),
        "a casa tem pendência de arquitetura"
    );
    assert!(pendencias_do_caderno(projeto, TipoDeCaderno::Marcenaria).is_empty());

    let op_pr = OpcoesDaPrancha::default();
    let op_pdf = OpcoesDoPdf::default();
    match exportar_pdf_do_caderno(
        projeto,
        TipoDeCaderno::Arquitetura,
        &ids_arq,
        &op_pr,
        &op_pdf,
        false,
    ) {
        Err(ErroExportacaoCaderno::PendenciasEmAberto(_)) => {}
        outro => panic!(
            "o PDF final da arquitetura devia ser recusado: {:?}",
            outro.is_ok()
        ),
    }
    assert!(
        exportar_pdf_do_caderno(
            projeto,
            TipoDeCaderno::Marcenaria,
            &ids_mar,
            &op_pr,
            &op_pdf,
            false
        )
        .is_ok(),
        "o PDF final da marcenaria sai mesmo com pendência de arquitetura"
    );

    let tem_conferir = |carimbo: &Carimbo| carimbo.campos.values().any(|v| v.contains("CONFERIR"));
    let selo_arq = selo_da_prancha_na_exportacao(projeto, ids_arq[0]).expect("selo");
    assert!(
        tem_conferir(&selo_arq),
        "a arquitetura leva o selo CONFERIR"
    );
    for id in &ids_mar {
        let selo_mar = selo_da_prancha_na_exportacao(projeto, *id).expect("selo");
        assert!(
            !tem_conferir(&selo_mar),
            "a marcenaria não leva o selo CONFERIR"
        );
    }
}

/// `marcar_editada_na_transacao` numa prancha de marcenaria mexe só na chave dela.
#[test]
fn marcar_editada_na_marcenaria_mexe_so_na_chave_dela() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let moveis = dois_armarios(&mut casa.projeto);
    let projeto = &mut casa.projeto;
    let plano = plano_marcenaria(&["Armário A", "Armário B"], &moveis);
    let id = aplicar_marcenaria(projeto, &plano)[0];
    let antes = projeto.obter(id).expect("prancha").carimbo.clone();

    projeto
        .transacao("marcar editada", |tx| marcar_editada_na_transacao(tx, id))
        .expect("marcar editada na transação");

    let depois = projeto.obter(id).expect("prancha").carimbo.clone();
    let mut esperado = antes.clone();
    esperado.campos.insert(
        CAMPO_ORIGEM_CADERNO_MOVEIS.to_owned(),
        ETIQUETA_EDITADO.to_owned(),
    );
    assert_eq!(depois, esperado, "só a chave de origem da marcenaria muda");
    assert!(
        !depois.campos.contains_key(CAMPO_ORIGEM_CADERNO),
        "a arquitetura não aparece"
    );
    assert_eq!(
        pranchas_editadas_do_caderno(projeto, TipoDeCaderno::Marcenaria),
        Vec::<Id<Prancha>>::new(),
        "editada à mão não aparece como mudada pela geração"
    );
    assert!(
        !pranchas_editadas_do_caderno(projeto, TipoDeCaderno::Arquitetura).contains(&id),
        "a lista de pranchas editadas da arquitetura não traz a da marcenaria"
    );
}

/// As chaves que a arquitetura grava são exatamente as de antes, e as da marcenaria são as próprias.
#[test]
fn chaves_da_arquitetura_gravadas_sao_as_de_antes() {
    assert_eq!(TipoDeCaderno::Arquitetura.campo_origem(), "ORIGEM_CADERNO");
    assert_eq!(
        TipoDeCaderno::Arquitetura.campo_assinatura(),
        "ASSINATURA_CADERNO"
    );
    assert_eq!(
        TipoDeCaderno::Arquitetura.campo_registro(),
        "CAMPOS_DO_CADERNO"
    );
    assert_eq!(TipoDeCaderno::Arquitetura.campo_nao_cabe(), "NAO_CABE");
    assert_eq!(
        TipoDeCaderno::Arquitetura.campo_nao_cabe_fixa(),
        "NAO_CABE_FIXA"
    );
    assert_eq!(
        TipoDeCaderno::Arquitetura.campo_modo(),
        Some("MODO_CADERNO")
    );
    assert_eq!(
        TipoDeCaderno::Marcenaria.campo_origem(),
        "ORIGEM_CADERNO_MOVEIS"
    );
    assert_eq!(
        TipoDeCaderno::Marcenaria.campo_assinatura(),
        "ASSINATURA_CADERNO_MOVEIS"
    );
    assert_eq!(
        TipoDeCaderno::Marcenaria.campo_registro(),
        "CAMPOS_DO_CADERNO_MOVEIS"
    );
    assert_eq!(
        TipoDeCaderno::Marcenaria.campo_nao_cabe(),
        "NAO_CABE_MOVEIS"
    );
    assert_eq!(
        TipoDeCaderno::Marcenaria.campo_nao_cabe_fixa(),
        "NAO_CABE_FIXA_MOVEIS"
    );
    assert_eq!(TipoDeCaderno::Marcenaria.campo_modo(), None);
    assert_eq!(
        TipoDeCaderno::Marcenaria.nome_da_transacao(),
        "Gerar caderno dos móveis"
    );
    assert_eq!(
        TipoDeCaderno::Arquitetura.nome_da_transacao(),
        "Gerar caderno de arquitetura"
    );

    for chave in [
        "ORIGEM_CADERNO",
        "MODO_CADERNO",
        "NAO_CABE",
        "NAO_CABE_FIXA",
        "ASSINATURA_CADERNO",
        "CAMPOS_DO_CADERNO",
        "ORIGEM_CADERNO_MOVEIS",
        "ASSINATURA_CADERNO_MOVEIS",
        "CAMPOS_DO_CADERNO_MOVEIS",
        "NAO_CABE_MOVEIS",
        "NAO_CABE_FIXA_MOVEIS",
        "NAO_CABE_FOLHA_FIXA_MOVEIS",
    ] {
        assert!(e_campo_interno_do_caderno(chave), "{chave} é campo interno");
    }
    assert!(!e_campo_interno_do_caderno("ESCRITORIO"));

    // A prancha da arquitetura gerada tem só as chaves de antes (mais o que o plano pôs).
    let mut casa = casa_d7::montar_casa_d7_completa();
    let ids = aplicar_arquitetura(&mut casa.projeto);
    let carimbo = &casa.projeto.obter(ids[0]).expect("prancha").carimbo;
    let internas: Vec<&str> = carimbo
        .campos
        .keys()
        .map(String::as_str)
        .filter(|k| e_campo_interno_do_caderno(k))
        .collect();
    assert_eq!(
        internas,
        [
            "ASSINATURA_CADERNO",
            "CAMPOS_DO_CADERNO",
            "MODO_CADERNO",
            "ORIGEM_CADERNO"
        ],
        "a arquitetura grava as chaves internas de sempre"
    );
    assert!(!carimbo.campos.keys().any(|k| k.ends_with("_MOVEIS")));
    assert_eq!(
        carimbo.campos.get("ORIGEM_CADERNO").map(String::as_str),
        Some(ETIQUETA_GERADO)
    );
}

/// Um passo de desfazer tira o caderno da marcenaria inteiro e deixa a arquitetura como estava.
#[test]
fn um_passo_de_desfazer_tira_o_caderno_inteiro() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let moveis = dois_armarios(&mut casa.projeto);
    let projeto = &mut casa.projeto;
    aplicar_arquitetura(projeto);
    let antes_arq = fotos(projeto, TipoDeCaderno::Arquitetura);
    let pranchas_antes = projeto.pranchas().iter().count();
    let vistas_antes = projeto.vistas().iter().count();
    let desenhos_antes = projeto.desenhos().iter().count();

    let plano = plano_marcenaria(&["Armário A", "Armário B"], &moveis);
    let (res, registro) = aplicar_caderno(
        projeto,
        TipoDeCaderno::Marcenaria,
        &plano,
        |_, _| Vec::new(),
        (0.0, 0.0),
    )
    .expect("aplicar a marcenaria");
    assert_eq!(res.pranchas_criadas.len(), 2);
    assert!(projeto.pranchas().iter().count() > pranchas_antes);
    assert!(
        projeto.vistas().iter().count() > vistas_antes,
        "o caderno criou vistas"
    );
    assert!(
        projeto.desenhos().iter().count() > desenhos_antes,
        "o caderno criou desenhos"
    );

    let mut historico = Historico::novo(100);
    historico.registrar(registro);
    historico.desfazer(projeto).expect("desfazer");

    assert_eq!(
        projeto.pranchas().iter().count(),
        pranchas_antes,
        "o caderno inteiro saiu"
    );
    assert_eq!(
        projeto.vistas().iter().count(),
        vistas_antes,
        "o desfazer tira as vistas do caderno"
    );
    assert_eq!(
        projeto.desenhos().iter().count(),
        desenhos_antes,
        "o desfazer tira os desenhos do caderno"
    );
    assert!(ids_do_caderno(projeto, TipoDeCaderno::Marcenaria).is_empty());
    assert_eq!(fotos(projeto, TipoDeCaderno::Arquitetura), antes_arq);
}

// ---- Provas da correção 1 do M5a ----

/// FNV-1a de 64 bits, igual ao do caderno (a impressão digital gravada em `ASSINATURA_CADERNO`).
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Uma janela de tamanho comum que mostra `vista`.
fn janela_da_vista(vista: Id<DefinicaoDeVista>) -> Entidade2D {
    Entidade2D {
        id: Id::novo(),
        comuns: Propriedades::default(),
        forma: Forma2D::Janela(Janela {
            largura: 100.0,
            altura: 80.0,
            altura_vista: 80.0 * 50.0,
            vista: Some(vista),
            ..Janela::default()
        }),
    }
}

/// Prancha feita à mão no teste: `campos` no carimbo e uma janela para cada vista, na folha 0.
fn criar_prancha_com_vistas(
    projeto: &mut Projeto,
    nome: &str,
    numero: u32,
    campos: BTreeMap<String, String>,
    vistas: &[Id<DefinicaoDeVista>],
) -> Id<Prancha> {
    let mut prancha = Prancha::nova(nome, numero, FormatoDaPrancha::A3_PAISAGEM);
    prancha.carimbo.campos = campos;
    let (id, _) = projeto
        .transacao("prancha de teste", |tx| {
            let id = tx.criar_prancha(prancha)?;
            let id_des = tx.garantir_desenho_da_prancha(id)?;
            tx.alterar(id_des, |des: &mut Desenho2D| {
                if des.documento.folhas.is_empty() {
                    des.documento.folhas.push(Folha::nova("Folha"));
                    des.documento.folha_ativa = Some(0);
                }
                des.documento.folhas[0]
                    .entidades
                    .extend(vistas.iter().map(|v| janela_da_vista(*v)));
            })?;
            Ok(id)
        })
        .expect("criar a prancha de teste");
    id
}

/// Põe mais uma janela que mostra `vista` na folha 0 de uma prancha que já existe.
fn mostrar_vista(projeto: &mut Projeto, prancha: Id<Prancha>, vista: Id<DefinicaoDeVista>) {
    let id_des = projeto
        .vista()
        .desenho_da_prancha(prancha)
        .map(|(id, _)| id)
        .expect("desenho da prancha");
    projeto
        .transacao("mostrar vista de outro caderno", |tx| {
            tx.alterar(id_des, |des: &mut Desenho2D| {
                des.documento.folhas[0]
                    .entidades
                    .push(janela_da_vista(vista));
            })
        })
        .expect("mostrar a vista");
}

/// Os textos que a prancha leva na camada `AX-QUADRO` do papel (folha 0).
fn textos_no_papel(projeto: &Projeto, id: Id<Prancha>) -> Vec<String> {
    let (_, des) = projeto
        .vista()
        .desenho_da_prancha(id)
        .expect("desenho da prancha");
    des.documento.folhas[0]
        .entidades
        .iter()
        .filter(|e| e.comuns.camada == "AX-QUADRO")
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

/// Quantas entidades a prancha leva na camada `AX-QUADRO` do papel (folha 0).
fn entidades_no_papel(projeto: &Projeto, id: Id<Prancha>) -> usize {
    let (_, des) = projeto
        .vista()
        .desenho_da_prancha(id)
        .expect("desenho da prancha");
    des.documento.folhas[0]
        .entidades
        .iter()
        .filter(|e| e.comuns.camada == "AX-QUADRO")
        .count()
}

/// A camada `AX-QUADRO` existe no documento da prancha.
fn camada_quadro_existe(projeto: &Projeto, id: Id<Prancha>) -> bool {
    let (_, des) = projeto
        .vista()
        .desenho_da_prancha(id)
        .expect("desenho da prancha");
    des.documento.camadas.iter().any(|c| c.nome == "AX-QUADRO")
}

/// Onde a vista 1 (a da marcenaria) aparece na prova de `vista_de_mesmo_nome_na_marcenaria_nao_responde_pela_arquitetura`.
#[derive(Clone, Copy)]
enum OndeFicaAVista {
    SoNaMarcenaria,
    NaMarcenariaEEmMao,
    EmNenhuma,
}

/// Descrições das pendências de vista que não cabe, com a vista 1 (marcenaria, escala `escala_mar`) e a
/// vista 2 (arquitetura, escala `escala_arq`), ambas "Armário", e a prancha da arquitetura gerada ou editada.
fn nao_cabe_com_duas_vistas(
    escala_mar: u32,
    escala_arq: u32,
    editada: bool,
    onde: OndeFicaAVista,
) -> Vec<String> {
    let v1: Id<DefinicaoDeVista> = Id::de_uuid(Uuid::from_u128(1));
    let v2: Id<DefinicaoDeVista> = Id::de_uuid(Uuid::from_u128(2));
    let mut casa = casa_d7::montar_casa_d7_completa();
    let movel = dois_armarios(&mut casa.projeto)[0];
    let projeto = &mut casa.projeto;
    projeto
        .transacao("duas vistas Armário", |tx| {
            tx.inserir_com_id(
                v1,
                DefinicaoDeVista::nova(
                    "Armário",
                    EscalaDaVista::nova(escala_mar).expect("escala da marcenaria"),
                    TipoDaVista::Detalhe { movel },
                ),
            )?;
            tx.inserir_com_id(
                v2,
                DefinicaoDeVista::nova(
                    "Armário",
                    EscalaDaVista::nova(escala_arq).expect("escala da arquitetura"),
                    TipoDaVista::Detalhe { movel },
                ),
            )?;
            Ok(())
        })
        .expect("as duas vistas");

    let origem = if editada {
        ETIQUETA_EDITADO
    } else {
        ETIQUETA_GERADO
    };
    let mut campos_arq = BTreeMap::new();
    campos_arq.insert("ORIGEM_CADERNO".to_owned(), origem.to_owned());
    campos_arq.insert("ASSINATURA_CADERNO".to_owned(), "0".to_owned());
    campos_arq.insert("NAO_CABE".to_owned(), "Armário".to_owned());
    campos_arq.insert("NAO_CABE_FIXA".to_owned(), "sim".to_owned());
    criar_prancha_com_vistas(projeto, "Arquitetura de teste", 1, campos_arq, &[v2]);

    let mut campos_mar = BTreeMap::new();
    campos_mar.insert(
        CAMPO_ORIGEM_CADERNO_MOVEIS.to_owned(),
        ETIQUETA_GERADO.to_owned(),
    );
    if !matches!(onde, OndeFicaAVista::EmNenhuma) {
        criar_prancha_com_vistas(projeto, "Marcenaria de teste", 2, campos_mar, &[v1]);
    }
    if matches!(onde, OndeFicaAVista::NaMarcenariaEEmMao) {
        criar_prancha_com_vistas(projeto, "À mão", 3, BTreeMap::new(), &[v1]);
    }

    pendencias(projeto)
        .into_iter()
        .filter(|p| matches!(p.tipo, TipoDePendencia::VistaNaoCabe))
        .map(|p| p.descricao)
        .collect()
}

/// B1 (A1): a vista da marcenaria, de mesmo nome e `Id` menor, não muda o que a arquitetura mede.
#[test]
fn vista_de_mesmo_nome_na_marcenaria_nao_responde_pela_arquitetura() {
    // Gerada, a marcenaria só: a 1:20 da arquitetura é a escolhida, não a 1:50 da marcenaria.
    let d = nao_cabe_com_duas_vistas(50, 20, false, OndeFicaAVista::SoNaMarcenaria);
    assert_eq!(d.len(), 1, "gerada, só na marcenaria: {d:?}");
    assert!(d[0].contains("a 1:20 escolhida"), "gerada: {d:?}");

    // Editada, a marcenaria só, a 1:1 da marcenaria não cabe e a 1:50 da arquitetura cabe: nenhuma.
    let d = nao_cabe_com_duas_vistas(1, 50, true, OndeFicaAVista::SoNaMarcenaria);
    assert!(d.is_empty(), "editada, a da arquitetura cabe: {d:?}");

    // Editada, a marcenaria só, a 1:50 da marcenaria cabe e a 1:1 da arquitetura não: uma.
    let d = nao_cabe_com_duas_vistas(50, 1, true, OndeFicaAVista::SoNaMarcenaria);
    assert_eq!(d.len(), 1, "editada, a da arquitetura não cabe: {d:?}");
    assert!(d[0].contains("a 1:1 escolhida"), "editada: {d:?}");

    // Gerada, sem vista em prancha nenhuma: a 1:50 escolhida, como antes do M5a.
    let d = nao_cabe_com_duas_vistas(50, 20, false, OndeFicaAVista::EmNenhuma);
    assert_eq!(d.len(), 1, "sem prancha: {d:?}");
    assert!(d[0].contains("a 1:50 escolhida"), "sem prancha: {d:?}");

    // Gerada, a vista na marcenaria e numa prancha feita à mão: a 1:50 escolhida (vista de fora não sai).
    let d = nao_cabe_com_duas_vistas(50, 20, false, OndeFicaAVista::NaMarcenariaEEmMao);
    assert_eq!(d.len(), 1, "vista também à mão: {d:?}");
    assert!(
        d[0].contains("a 1:50 escolhida"),
        "vista também à mão: {d:?}"
    );
}

/// B2 (A2): cada prancha leva o seu papel, também sem `incluir_quadros`; a camada só existe onde há papel.
#[test]
fn entidades_de_papel_diferentes_por_prancha() {
    let texto_do_papel = |i: usize| Entidade2D {
        id: Id::de_uuid(Uuid::from_u128(1000 + i as u128)),
        comuns: Propriedades {
            camada: "AX-QUADRO".to_owned(),
            ..Propriedades::default()
        },
        forma: Forma2D::Texto(Texto {
            valor: format!("QUADRO {i}"),
            ..Texto::default()
        }),
    };

    // Marcenaria, duas pranchas sem `incluir_quadros`, cada uma com o seu texto.
    let mut casa = casa_d7::montar_casa_d7_completa();
    let moveis = dois_armarios(&mut casa.projeto);
    let mut plano = plano_marcenaria(&["Armário A", "Armário B"], &moveis);
    for pp in &mut plano.pranchas {
        pp.incluir_quadros = false;
    }
    let projeto = &mut casa.projeto;
    let (res, _) = aplicar_caderno(
        projeto,
        TipoDeCaderno::Marcenaria,
        &plano,
        |k, _| vec![texto_do_papel(k)],
        (0.0, 0.0),
    )
    .expect("aplicar a marcenaria com papel");
    for (i, id) in res.pranchas_criadas.iter().enumerate() {
        assert_eq!(
            textos_no_papel(projeto, *id),
            vec![format!("QUADRO {i}")],
            "a prancha {i} tem só o seu texto, em AX-QUADRO"
        );
        assert!(
            camada_quadro_existe(projeto, *id),
            "a camada AX-QUADRO existe"
        );
    }
    assert!(
        pranchas_editadas_do_caderno(projeto, TipoDeCaderno::Marcenaria).is_empty(),
        "gerar o papel não deixa prancha editada"
    );

    // Regerar com o mesmo plano: os mesmos ids, e nenhuma prancha preservada.
    let (res2, _) = aplicar_caderno(
        projeto,
        TipoDeCaderno::Marcenaria,
        &plano,
        |k, _| vec![texto_do_papel(k)],
        (0.0, 0.0),
    )
    .expect("regerar a marcenaria");
    assert_eq!(res2.pranchas_criadas, res.pranchas_criadas, "mesmos ids");
    assert!(res2.pranchas_preservadas.is_empty(), "nenhuma preservada");

    // Sem papel nenhum e sem `incluir_quadros`, a camada AX-QUADRO não é criada.
    let mut casa2 = casa_d7::montar_casa_d7_completa();
    let moveis2 = dois_armarios(&mut casa2.projeto);
    let mut plano2 = plano_marcenaria(&["Armário A"], &moveis2);
    plano2.pranchas[0].incluir_quadros = false;
    let (res3, _) = aplicar_caderno(
        &mut casa2.projeto,
        TipoDeCaderno::Marcenaria,
        &plano2,
        |_, _| Vec::new(),
        (0.0, 0.0),
    )
    .expect("aplicar sem papel");
    assert!(
        !camada_quadro_existe(&casa2.projeto, res3.pranchas_criadas[0]),
        "sem papel e sem quadros, sem camada"
    );

    // Arquitetura: a prancha do plano sem `incluir_quadros` não ganha quadro; alguma com ele ganha.
    let mut casa3 = casa_d7::montar_casa_d7_completa();
    let mut plano_arq = gerar(&casa3.projeto, &OpcoesDoCaderno::default());
    plano_arq.pranchas[0].incluir_quadros = false;
    let ids = aplicar(&mut casa3.projeto, &plano_arq)
        .expect("aplicar a arquitetura")
        .pranchas_criadas;
    assert_eq!(
        entidades_no_papel(&casa3.projeto, ids[0]),
        0,
        "a prancha sem incluir_quadros não ganha quadro"
    );
    assert!(
        ids.iter()
            .zip(plano_arq.pranchas.iter())
            .any(|(id, pp)| pp.incluir_quadros && entidades_no_papel(&casa3.projeto, *id) > 0),
        "ao menos uma prancha com incluir_quadros ganha quadros em AX-QUADRO"
    );
}

/// B3 (A4): o selo da exportação com os dois cadernos e uma prancha feita à mão.
#[test]
fn selo_da_exportacao_com_os_dois_cadernos_e_uma_prancha_a_mao() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let moveis = dois_armarios(&mut casa.projeto);
    let projeto = &mut casa.projeto;
    let ids_arq = aplicar_arquitetura(projeto);
    let plano = plano_marcenaria(&["Armário A", "Armário B"], &moveis);
    let ids_mar = aplicar_marcenaria(projeto, &plano);
    let mao = criar_prancha_com_vistas(projeto, "À mão", 900, BTreeMap::new(), &[]);

    let fase_arq = projeto
        .obter(ids_arq[0])
        .and_then(|p| p.carimbo.campos.get("FASE"))
        .map(String::as_str);
    assert_eq!(
        fase_arq,
        Some("Projeto Executivo"),
        "antes, a FASE é a padrão"
    );
    let antes: Vec<(Id<Prancha>, String)> = projeto
        .pranchas()
        .iter()
        .map(|(id, p)| (id, json(p)))
        .collect();

    let copia = projeto_com_selo_da_exportacao(projeto, &[ids_arq[0], ids_mar[0], mao])
        .expect("há pranchas de caderno");

    let selo_arq = &copia.obter(ids_arq[0]).expect("prancha").carimbo;
    assert_eq!(
        selo_arq.campos.get("FASE").map(String::as_str),
        Some("CONFERIR"),
        "a arquitetura leva CONFERIR na FASE"
    );
    assert_eq!(
        selo_arq.campos.get("OBSERVACOES").map(String::as_str),
        Some("CONFERIR"),
        "a arquitetura leva CONFERIR nas observações"
    );
    for id in [ids_mar[0], mao] {
        assert_eq!(
            json(copia.obter(id).expect("prancha")),
            json(projeto.obter(id).expect("prancha")),
            "a marcenaria e a feita à mão saem iguais às originais"
        );
    }
    assert!(
        projeto_com_selo_da_exportacao(projeto, &[mao]).is_none(),
        "só com a prancha feita à mão, não há cópia"
    );
    let depois: Vec<(Id<Prancha>, String)> = projeto
        .pranchas()
        .iter()
        .map(|(id, p)| (id, json(p)))
        .collect();
    assert_eq!(antes, depois, "o projeto original não muda");
}

/// B4 (A-compartilhada): uma vista que a prancha de um caderno mostra, de outro caderno, não sai com o dono
/// dela quando ele é regerado, nos dois sentidos.
#[test]
fn vista_compartilhada_nao_sai_com_o_caderno_dela() {
    for arquitetura_mostra in [true, false] {
        let mut casa = casa_d7::montar_casa_d7_completa();
        let moveis = dois_armarios(&mut casa.projeto);
        let plano = plano_marcenaria(&["Armário A", "Armário B"], &moveis);
        let projeto = &mut casa.projeto;
        let ids_arq = aplicar_arquitetura(projeto);
        let ids_mar = aplicar_marcenaria(projeto, &plano);
        let (tipo_mostra, pranchas_que_mostram, tipo_dono, pranchas_donas) = if arquitetura_mostra {
            (
                TipoDeCaderno::Arquitetura,
                &ids_arq,
                TipoDeCaderno::Marcenaria,
                &ids_mar,
            )
        } else {
            (
                TipoDeCaderno::Marcenaria,
                &ids_mar,
                TipoDeCaderno::Arquitetura,
                &ids_arq,
            )
        };
        let vista_emprestada = vistas_da_prancha(projeto, pranchas_donas[0])[0];
        mostrar_vista(projeto, pranchas_que_mostram[0], vista_emprestada);
        let antes_mostra = fotos(projeto, tipo_mostra);

        // Regera o dono da vista.
        let nova_dona = if tipo_dono == TipoDeCaderno::Marcenaria {
            aplicar_marcenaria(projeto, &plano)[0]
        } else {
            aplicar_arquitetura(projeto)[0]
        };

        assert_eq!(
            fotos(projeto, tipo_mostra),
            antes_mostra,
            "o caderno que mostra a vista emprestada não muda"
        );
        assert!(
            projeto.vistas().obter(vista_emprestada).is_some(),
            "a vista emprestada continua no projeto"
        );
        let vistas_novas = vistas_da_prancha(projeto, nova_dona);
        assert!(
            !vistas_novas.is_empty() && !vistas_novas.contains(&vista_emprestada),
            "a prancha nova do dono mostra uma vista de outro Id"
        );
    }
}

/// B5 (A-nome): uma vista da marcenaria com o nome de uma vista da arquitetura não cruza com ela.
#[test]
fn nome_de_vista_igual_nos_dois_cadernos_nao_cruza() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let moveis = dois_armarios(&mut casa.projeto);
    let projeto = &mut casa.projeto;
    let ids_arq = aplicar_arquitetura(projeto);
    let vista_arq = vistas_da_prancha(projeto, ids_arq[0])[0];
    let nome_arq = projeto
        .vistas()
        .obter(vista_arq)
        .expect("vista da arquitetura")
        .nome
        .clone();

    let mut plano = plano_marcenaria(&["Armário A"], &moveis[..1]);
    plano.vistas[0].definicao.nome = nome_arq;
    let antes_arq = fotos(projeto, TipoDeCaderno::Arquitetura);
    let ids_mar = aplicar_marcenaria(projeto, &plano);
    let vista_mar = vistas_da_prancha(projeto, ids_mar[0])[0];
    assert_ne!(vista_mar, vista_arq, "a vista da marcenaria tem outro Id");
    assert_eq!(
        fotos(projeto, TipoDeCaderno::Arquitetura),
        antes_arq,
        "gerar a marcenaria não muda a arquitetura"
    );

    // Regerar a marcenaria mantém a vista dela.
    aplicar_marcenaria(projeto, &plano);
    assert_eq!(
        vistas_da_prancha(projeto, ids_mar[0])[0],
        vista_mar,
        "a vista da marcenaria mantém o Id ao regerar"
    );

    // Regerar a arquitetura: a marcenaria fica igual, e a vista da arquitetura mantém o Id.
    let antes_mar = fotos(projeto, TipoDeCaderno::Marcenaria);
    let ids_arq_novo = aplicar_arquitetura(projeto);
    assert_eq!(
        fotos(projeto, TipoDeCaderno::Marcenaria),
        antes_mar,
        "regerar a arquitetura não muda a marcenaria"
    );
    assert_eq!(
        vistas_da_prancha(projeto, ids_arq_novo[0])[0],
        vista_arq,
        "a vista da arquitetura mantém o Id"
    );
}

/// O registro (JSON) dos campos do caderno da marcenaria, como ele vai para `CAMPOS_DO_CADERNO_MOVEIS`.
fn registro_da_marcenaria(campos: &[(&str, &str)]) -> String {
    let mapa: BTreeMap<String, String> = campos
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    json(&mapa)
}

/// B6 (A5.1 e registro): a prancha editada da marcenaria recebe os campos novos, e a que não foi editada também.
#[test]
fn prancha_editada_da_marcenaria_recebe_os_campos_novos() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let moveis = dois_armarios(&mut casa.projeto);
    let projeto = &mut casa.projeto;
    aplicar_arquitetura(projeto);
    let antes_arq = fotos(projeto, TipoDeCaderno::Arquitetura);

    let plano = plano_marcenaria_com_campos(
        &["Armário A", "Armário B"],
        &moveis,
        "Marcenaria de Teste",
        "Projeto Executivo",
    );
    let criadas = aplicar_marcenaria(projeto, &plano);
    let (editada, nao_editada) = (criadas[0], criadas[1]);
    marcar_prancha_editada(projeto, editada).expect("marcar editada");
    projeto
        .transacao("FASE à mão", |tx| {
            tx.alterar(editada, |p: &mut Prancha| {
                p.carimbo
                    .campos
                    .insert("FASE".to_owned(), "Digitada".to_owned());
            })
        })
        .expect("mudar a FASE à mão");

    let plano_novo = plano_marcenaria_com_campos(
        &["Armário A", "Armário B"],
        &moveis,
        "Marcenaria Nova",
        "Estudo",
    );
    let res = aplicar_caderno(
        projeto,
        TipoDeCaderno::Marcenaria,
        &plano_novo,
        |_, _| Vec::new(),
        (0.0, 0.0),
    )
    .expect("regerar a marcenaria")
    .0;

    assert!(
        res.pranchas_preservadas.contains(&editada),
        "a editada fica"
    );
    let ed = projeto.obter(editada).expect("prancha editada");
    assert_eq!(
        ed.carimbo.campos.get("ESCRITORIO").map(String::as_str),
        Some("Marcenaria Nova"),
        "a editada recebe o escritório novo"
    );
    assert_eq!(
        ed.carimbo.campos.get("FASE").map(String::as_str),
        Some("Digitada"),
        "a FASE digitada à mão fica"
    );
    assert_eq!(
        ed.carimbo
            .campos
            .get(CAMPO_ORIGEM_CADERNO_MOVEIS)
            .map(String::as_str),
        Some(ETIQUETA_EDITADO),
        "a editada continua editada"
    );
    assert_eq!(
        ed.carimbo
            .campos
            .get("CAMPOS_DO_CADERNO_MOVEIS")
            .map(String::as_str),
        Some(
            registro_da_marcenaria(&[("ESCRITORIO", "Marcenaria Nova"), ("FASE", "Estudo")])
                .as_str()
        ),
        "o registro da editada passa a ser o dos campos novos"
    );

    let nao = projeto.obter(nao_editada).expect("prancha substituída");
    assert_eq!(
        nao.carimbo.campos.get("ESCRITORIO").map(String::as_str),
        Some("Marcenaria Nova"),
        "a não editada recebe o escritório novo"
    );
    assert_eq!(
        nao.carimbo.campos.get("FASE").map(String::as_str),
        Some("Estudo"),
        "a não editada recebe a FASE nova"
    );
    assert_eq!(
        fotos(projeto, TipoDeCaderno::Arquitetura),
        antes_arq,
        "a arquitetura não muda"
    );
}

/// A impressão digital `DaP5` (sem os campos, com a revisão e a data), como a gravou a arquitetura antes da S2.
fn assinatura_da_p5(projeto: &Projeto, id: Id<Prancha>) -> String {
    let prancha = projeto.obter(id).expect("prancha");
    let (_, des) = projeto
        .vista()
        .desenho_da_prancha(id)
        .expect("desenho da prancha");
    let mut carimbo = prancha.carimbo.clone();
    carimbo.campos.clear();
    let texto = json(&(
        &prancha.nome,
        prancha.numero,
        &prancha.formato,
        &prancha.margens,
        &carimbo,
        &des.documento,
    ));
    format!("{:016x}", fnv1a(texto.as_bytes()))
}

/// B7 (A-assinatura): a impressão digital antiga vale na arquitetura e não vale na marcenaria.
#[test]
fn assinatura_antiga_nao_vale_na_marcenaria() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let moveis = dois_armarios(&mut casa.projeto);
    let projeto = &mut casa.projeto;

    // Arquitetura: a DaP5 é aceita, então a prancha não aparece como editada.
    let ids_arq = aplicar_arquitetura(projeto);
    let digest_arq = assinatura_da_p5(projeto, ids_arq[0]);
    projeto
        .transacao("assinatura DaP5 da arquitetura", |tx| {
            tx.alterar(ids_arq[0], |p: &mut Prancha| {
                p.carimbo
                    .campos
                    .insert("ASSINATURA_CADERNO".to_owned(), digest_arq.clone());
            })
        })
        .expect("gravar a assinatura");
    assert!(
        !pranchas_editadas_do_caderno(projeto, TipoDeCaderno::Arquitetura).contains(&ids_arq[0]),
        "a DaP5 vale na arquitetura"
    );

    // Marcenaria: só a impressão digital atual vale; a DaP5 faz a prancha parecer editada.
    let plano = plano_marcenaria(&["Armário A", "Armário B"], &moveis);
    let ids_mar = aplicar_marcenaria(projeto, &plano);
    assert!(
        !pranchas_editadas_do_caderno(projeto, TipoDeCaderno::Marcenaria).contains(&ids_mar[0]),
        "logo depois de gerar, a prancha não está editada"
    );
    let digest_mar = assinatura_da_p5(projeto, ids_mar[0]);
    projeto
        .transacao("assinatura DaP5 da marcenaria", |tx| {
            tx.alterar(ids_mar[0], |p: &mut Prancha| {
                p.carimbo
                    .campos
                    .insert("ASSINATURA_CADERNO_MOVEIS".to_owned(), digest_mar.clone());
            })
        })
        .expect("gravar a assinatura da marcenaria");
    assert!(
        pranchas_editadas_do_caderno(projeto, TipoDeCaderno::Marcenaria).contains(&ids_mar[0]),
        "a DaP5 não vale na marcenaria"
    );
}
