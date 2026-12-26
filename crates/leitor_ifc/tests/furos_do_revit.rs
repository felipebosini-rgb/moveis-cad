//! `OpcoesDoRevit::aceitar_furos_do_revit`: o furo que vem como malha entra como porta, janela ou vão, também
//! com o fundo inclinado para fora, e o vão vazio que só encosta na parede é ignorado. As regras da malha estão
//! nos testes de `src/conversao/furo.rs`; aqui, o que sai na conversão.

mod comum;

use std::time::{Duration, Instant};

use comum::eixo::{
    Folha, MalhaTeste, ParedeTeste, Uso, VaoTeste, avisos, comprimento, converter_com,
    guid_da_janela_da_malha, guid_do_vao_em_malha, ifc_de_paredes, mesma_conversao, perto, trocar,
    unica,
};
use comum::{aplicar_em_memoria, arquivos_publicos};
use leitor_ifc::{
    Conversao, MotivoReferencia, OpcoesConversao, OpcoesDoRevit, PeitorilSimplificado,
    QUEDA_GRANDE_MM,
};
use modelo::{Abertura, Projeto, TipoAbertura};

fn ligada(paredes: &[ParedeTeste]) -> Conversao {
    converter_com(ifc_de_paredes(paredes), OpcoesDoRevit::ligadas())
}

/// O que fica ligado sem a opção deste arquivo de testes.
fn sem_os_furos() -> OpcoesDoRevit {
    OpcoesDoRevit {
        aceitar_furos_do_revit: false,
        ..OpcoesDoRevit::ligadas()
    }
}

/// Parede de 4 m no X, com as faces em y = -100 e y = 100.
fn parede() -> ParedeTeste {
    ParedeTeste::caixa(0.0, 4000.0, -100.0, 100.0).com_uso(Uso::NaParede("AXIS2"))
}

/// Peitoril plano em 900 mm desde antes da face de baixo até y = 20, e dali uma rampa que desce 60 mm em
/// 100 mm e passa da face de cima. Dentro da parede ela desce 48 mm.
const FUNDO_PARA_CIMA: [(f64, f64); 5] = [
    (-150.0, 900.0),
    (20.0, 900.0),
    (120.0, 840.0),
    (120.0, 2100.0),
    (-150.0, 2100.0),
];

/// O mesmo furo com a rampa do outro lado da parede.
fn fundo_para_baixo() -> Vec<(f64, f64)> {
    FUNDO_PARA_CIMA.iter().map(|(y, z)| (-y, *z)).collect()
}

fn furo(perfil: &[(f64, f64)], folha: Folha) -> MalhaTeste {
    MalhaTeste::prisma(perfil, 1000.0, 1800.0, folha)
}

fn janela() -> MalhaTeste {
    furo(&FUNDO_PARA_CIMA, Folha::Janela)
}

fn unica_abertura(c: &Conversao) -> &Abertura {
    assert_eq!(c.aberturas.len(), 1, "{:?}", c.avisos);
    &c.aberturas[0].1
}

fn medidas(a: &Abertura, (posicao, largura, altura, peitoril): (f64, f64, f64, f64)) -> bool {
    perto(a.posicao, posicao)
        && perto(a.largura, largura)
        && perto(a.altura, altura)
        && perto(a.peitoril, peitoril)
}

fn motivos(c: &Conversao) -> Vec<(&str, MotivoReferencia)> {
    c.pendentes_de_referencia
        .iter()
        .map(|p| (p.tipo_ifc.as_str(), p.motivo.clone()))
        .collect()
}

/// O motivo do vão que não virou nativo e não tem malha própria sai no aviso `IR020` dele.
fn motivo_do_vao(c: &Conversao, guid: &str) -> String {
    c.avisos
        .iter()
        .find(|a| a.codigo == "IR020" && a.global_id.as_deref() == Some(guid))
        .unwrap_or_else(|| panic!("sem IR020: {:?}", c.avisos))
        .texto
        .clone()
}

#[test]
fn vem_desligada_e_desligada_o_furo_em_malha_leva_a_parede_para_referencia() {
    assert!(!OpcoesConversao::default().revit.aceitar_furos_do_revit);
    assert!(OpcoesDoRevit::ligadas().aceitar_furos_do_revit);
    for revit in [OpcoesDoRevit::default(), sem_os_furos()] {
        let c = converter_com(ifc_de_paredes(&[parede().com_malha(janela())]), revit);
        assert!(c.paredes.is_empty() && c.aberturas.is_empty());
        assert!(c.peitoris_simplificados.is_empty());
        assert_eq!((avisos(&c, "IR018"), avisos(&c, "IR031")), (1, 0));
        assert!(
            motivo_do_vao(&c, &guid_do_vao_em_malha(0, 0)).contains("IFCPOLYGONALFACESET não é")
        );
    }
}

#[test]
fn o_peitoril_vale_pelo_trecho_plano_com_aviso_e_queda() {
    for perfil in [FUNDO_PARA_CIMA.to_vec(), fundo_para_baixo()] {
        let c = ligada(&[parede().com_malha(furo(&perfil, Folha::Janela))]);
        unica(&c);
        let a = unica_abertura(&c);
        assert_eq!(a.tipo, TipoAbertura::Janela);
        assert!(medidas(a, (1000.0, 800.0, 1200.0, 900.0)), "{a:?}");

        let [p] = &c.peitoris_simplificados[..] else {
            panic!("{:?}", c.peitoris_simplificados);
        };
        let guid = guid_da_janela_da_malha(0, 0);
        assert_eq!((p.abertura, p.parede), (c.aberturas[0].0, c.paredes[0].0));
        assert_eq!(p.global_id, guid);
        assert!(perto(p.queda_mm, 48.0), "{p:?}");
        assert!(!p.tem_queda_grande());

        let a: Vec<_> = c.avisos.iter().filter(|a| a.codigo == "IR031").collect();
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].global_id.as_deref(), Some(&*guid));
        assert_eq!(a[0].nome.as_deref(), Some("Janela"));
        assert!(a[0].texto.contains("48 mm abaixo"), "{}", a[0].texto);
    }
}

#[test]
fn o_limite_da_queda_grande_nao_entra() {
    let com = |queda_mm: f64| {
        let c = ligada(&[parede().com_malha(janela())]);
        PeitorilSimplificado {
            queda_mm,
            ..c.peitoris_simplificados[0].clone()
        }
    };
    assert!(!com(QUEDA_GRANDE_MM).tem_queda_grande());
    assert!(com(QUEDA_GRANDE_MM + 0.2).tem_queda_grande());
}

#[test]
fn girada_trocada_invertida_e_em_triangulos_da_o_mesmo() {
    let porta = furo(
        &[
            (-200.0, 0.0),
            (300.0, 0.0),
            (300.0, 2100.0),
            (-200.0, 2100.0),
        ],
        Folha::Porta("SINGLE_SWING_LEFT", 0.0),
    );
    let deslocada = MalhaTeste {
        pontos: porta
            .pontos
            .iter()
            .map(|p| [p[0] + 1200.0, p[1], p[2]])
            .collect(),
        ..porta
    };
    for (graus, invertida) in [
        (0.0, false),
        (37.0, false),
        (180.0, false),
        (90.0, true),
        (211.0, true),
    ] {
        let base = ParedeTeste {
            invertida,
            ..parede()
                .em(5000.0, -3000.0, graus)
                .com_malha(janela())
                .com_malha(deslocada.clone())
        };
        let c = ligada(std::slice::from_ref(&base));
        let caso = format!("{graus} graus, invertida {invertida}");
        assert_eq!(c.aberturas.len(), 2, "{caso}: {:?}", c.avisos);
        assert!(
            medidas(&c.aberturas[0].1, (1000.0, 800.0, 1200.0, 900.0)),
            "{caso}"
        );
        assert!(
            medidas(&c.aberturas[1].1, (2200.0, 800.0, 2100.0, 0.0)),
            "{caso}"
        );
        assert_eq!(c.peitoris_simplificados.len(), 1, "{caso}");
        assert!(perto(c.peitoris_simplificados[0].queda_mm, 48.0), "{caso}");

        let mut em_triangulos = base.clone();
        for m in &mut em_triangulos.malhas {
            m.em_triangulos = true;
        }
        mesma_conversao(&c, &ligada(&[em_triangulos]), &caso);
    }
    // A espessura no X do placement: só a janela, porque o sentido da porta depende do giro da folha.
    for invertida in [false, true] {
        let base = ParedeTeste {
            invertida,
            ..parede().em(5000.0, -3000.0, 37.0).com_malha(janela())
        };
        let trocada = ligada(&[base.com_um_quarto_de_volta()]);
        let direta = ligada(std::slice::from_ref(&base));
        let (a, b) = (unica_abertura(&trocada), unica_abertura(&direta));
        // Com Z para baixo, a trocada corre no sentido contrário: conta do outro fim da parede.
        let posicao = if perto(trocada.paredes[0].1.inicio.x, direta.paredes[0].1.inicio.x) {
            b.posicao
        } else {
            4000.0 - b.posicao - b.largura
        };
        assert!(
            medidas(a, (posicao, b.largura, b.altura, b.peitoril)),
            "{a:?}\n{b:?}"
        );
        assert!(perto(trocada.peitoris_simplificados[0].queda_mm, 48.0));
    }
}

#[test]
fn bloco_reto_em_malha_da_o_mesmo_que_em_extrusao() {
    let bloco = [
        (-100.0, 0.0),
        (100.0, 0.0),
        (100.0, 2100.0),
        (-100.0, 2100.0),
    ];
    for folha in [Folha::Nenhuma, Folha::Porta("SINGLE_SWING_RIGHT", 0.0)] {
        let malha = ligada(&[parede().com_malha(furo(&bloco, folha))]);
        let extrusao = ligada(&[parede().com_vao(VaoTeste {
            centro: (1400.0, 0.0),
            medidas: (800.0, 200.0),
            z: 0.0,
            altura: 2100.0,
            folha,
        })]);
        let (a, b) = (unica_abertura(&malha), unica_abertura(&extrusao));
        assert_eq!(a.tipo, b.tipo);
        assert!(
            medidas(a, (b.posicao, b.largura, b.altura, b.peitoril)),
            "{a:?}\n{b:?}"
        );
        assert!(malha.peitoris_simplificados.is_empty());
        assert_eq!(avisos(&malha, "IR031"), 0);
    }
}

#[test]
fn o_que_desce_abaixo_da_base_da_parede_nao_conta_na_queda() {
    let no_piso: Vec<_> = FUNDO_PARA_CIMA
        .iter()
        .map(|(y, z)| (*y, z - 900.0))
        .collect();
    let c = ligada(&[parede().com_malha(furo(&no_piso, Folha::Janela))]);
    assert!(medidas(unica_abertura(&c), (1000.0, 800.0, 1200.0, 0.0)));
    assert!(c.peitoris_simplificados.is_empty() && avisos(&c, "IR031") == 0);
    // Com o trecho plano 30 mm acima da base, só 30 mm da rampa estão na parede.
    let perto_do_piso: Vec<_> = no_piso.iter().map(|(y, z)| (*y, z + 30.0)).collect();
    let c = ligada(&[parede().com_malha(furo(&perto_do_piso, Folha::Janela))]);
    assert!(perto(unica_abertura(&c).peitoril, 30.0));
    assert!(perto(c.peitoris_simplificados[0].queda_mm, 30.0));
    // Trecho plano abaixo da base: o vão sai da parede, como sempre.
    let abaixo: Vec<_> = no_piso.iter().map(|(y, z)| (*y, z - 10.0)).collect();
    let c = ligada(&[parede().com_malha(furo(&abaixo, Folha::Janela))]);
    assert!(c.paredes.is_empty() && avisos(&c, "IR007") == 1);
}

#[test]
fn cada_malha_recusada_leva_a_parede_para_referencia_com_o_motivo_certo() {
    let mudar = |quais: &[usize], k: usize, quanto: f64| {
        let mut m = janela();
        for &i in quais {
            m.pontos[i][k] += quanto;
        }
        m
    };
    let aberta = || {
        let mut m = janela();
        m.faces.pop();
        m
    };
    let dois = {
        let mut m = janela();
        let outro = MalhaTeste::prisma(&FUNDO_PARA_CIMA, 2500.0, 3000.0, Folha::Janela);
        let n = m.pontos.len();
        m.pontos.extend(outro.pontos);
        m.faces.extend(
            outro
                .faces
                .iter()
                .map(|f| f.iter().map(|i| i + n).collect::<Vec<_>>()),
        );
        m
    };
    let perfil = |p: &[(f64, f64)]| furo(p, Folha::Janela);
    use MotivoReferencia::*;
    for (malha, motivo) in [
        (mudar(&[8, 9], 0, 50.0), LateraisDoVaoNaoRetas),
        (mudar(&[8, 9], 2, 50.0), TopoDoVaoNaoHorizontal),
        (aberta(), MalhaDoVaoAberta),
        (dois, MalhaDoVaoComVariosFuros),
        (
            perfil(&[
                (-150.0, 900.0),
                (150.0, 800.0),
                (150.0, 2100.0),
                (-150.0, 2100.0),
            ]),
            FundoDoVaoSemTrechoPlano,
        ),
        (
            perfil(&[
                (-150.0, 900.0),
                (0.0, 900.0),
                (0.0, 850.0),
                (150.0, 850.0),
                (150.0, 2100.0),
                (-150.0, 2100.0),
            ]),
            FundoDoVaoIrregular,
        ),
        (
            perfil(&[
                (-150.0, 900.0),
                (50.0, 900.0),
                (50.0, 2100.0),
                (-150.0, 2100.0),
            ]),
            VaoNaoAtravessa,
        ),
    ] {
        for em_triangulos in [false, true] {
            let malha = MalhaTeste {
                em_triangulos,
                ..malha.clone()
            };
            let c = ligada(&[parede().com_malha(malha)]);
            assert!(c.paredes.is_empty() && c.aberturas.is_empty(), "{motivo:?}");
            let texto = motivo_do_vao(&c, &guid_do_vao_em_malha(0, 0));
            assert!(texto.contains(&motivo.to_string()), "{motivo:?}: {texto}");
            assert_eq!((avisos(&c, "IR018"), avisos(&c, "IR031")), (1, 0));
            assert!(c.peitoris_simplificados.is_empty());
            let da_parede = ("IFCWALL", VaoNaoNativoNaParede);
            assert!(motivos(&c).contains(&da_parede), "{:?}", motivos(&c));
        }
    }
}

#[test]
fn outro_vao_recusado_na_parede_tira_o_aviso_do_peitoril() {
    let recesso = VaoTeste {
        centro: (3000.0, 80.0),
        medidas: (500.0, 100.0),
        z: 900.0,
        altura: 600.0,
        folha: Folha::Nenhuma,
    };
    let c = ligada(&[parede().com_malha(janela()).com_vao(recesso)]);
    assert!(c.paredes.is_empty() && c.aberturas.is_empty());
    assert!(c.peitoris_simplificados.is_empty());
    assert_eq!((avisos(&c, "IR031"), avisos(&c, "IR032")), (0, 0));
}

/// Índice fora da lista, lista de pontos trocada, `PnIndex`: nada disso vira furo.
#[test]
fn malha_mal_escrita_nao_vira_furo() {
    let texto =
        |m: MalhaTeste| String::from_utf8(ifc_de_paredes(&[parede().com_malha(m)])).expect("texto");
    let tri = || texto(janela().em_triangulos());
    let casos = [
        trocar(tri(), "$,.T.,((", "$,.T.,((1,2,11),("),
        trocar(tri(), "$,.T.,((", "$,.T.,((1,2,0),("),
        trocar(tri(), "$,.T.,((", "$,.T.,((1,2),("),
        trocar(tri(), "$,.T.,((", "$,.T.,(7,("),
        trocar(
            tri(),
            ")),$);\n#1000011",
            ")),(2,1,3,4,5,6,7,8,9,10));\n#1000011",
        ),
        trocar(
            tri(),
            "IFCTRIANGULATEDFACESET(#1000004",
            "IFCTRIANGULATEDFACESET(#6",
        ),
        trocar(
            tri(),
            "IFCTRIANGULATEDFACESET(#1000004",
            "IFCTRIANGULATEDFACESET($",
        ),
        trocar(texto(janela()), ".T.,(#1000100", ".T.,(#1000999"),
    ];
    for (i, ifc) in casos.into_iter().enumerate() {
        let c = converter_com(ifc.into_bytes(), OpcoesDoRevit::ligadas());
        assert!(c.paredes.is_empty() && c.aberturas.is_empty(), "caso {i}");
        assert_eq!(avisos(&c, "IR018"), 1, "caso {i}");
    }
}

#[test]
fn malha_hostil_nao_prende_a_conversao() {
    // Um vão só, com milhares de pontos no contorno da lateral.
    let n = 20_000;
    let mut perfil = vec![(150.0, 2100.0), (-150.0, 2100.0)];
    perfil.extend((0..n).map(|i| {
        let x = f64::from(i) / f64::from(n - 1);
        (-150.0 + 300.0 * x, 900.0 - 50.0 * x)
    }));
    let grande = furo(&perfil, Folha::Nenhuma);
    let ifc = ifc_de_paredes(&[parede().com_malha(grande)]);
    let inicio = Instant::now();
    let c = converter_com(ifc, OpcoesDoRevit::ligadas());
    assert!(c.paredes.is_empty());
    assert!(
        motivo_do_vao(&c, &guid_do_vao_em_malha(0, 0))
            .contains(&MotivoReferencia::MalhaDoVaoComFacesDemais.to_string())
    );
    assert!(
        inicio.elapsed() < Duration::from_secs(30),
        "{:?}",
        inicio.elapsed()
    );

    // No limite de cantos (1.024), a leitura inteira roda, em muitas paredes. São seis por ponto do perfil.
    let fundo_com = |n: u32| -> Vec<(f64, f64)> {
        perfil[..2]
            .iter()
            .copied()
            .chain((0..n).map(|i| (-150.0 + 300.0 * f64::from(i) / f64::from(n - 1), 900.0)))
            .collect()
    };
    let c = ligada(&[parede().com_malha(furo(&fundo_com(169), Folha::Nenhuma))]);
    assert!(
        motivo_do_vao(&c, &guid_do_vao_em_malha(0, 0))
            .contains(&MotivoReferencia::MalhaDoVaoComFacesDemais.to_string())
    );
    let perfil = fundo_com(168);
    let paredes: Vec<ParedeTeste> = (0..200)
        .map(|i| {
            parede()
                .em(0.0, 1000.0 * f64::from(i), 0.0)
                .com_malha(furo(&perfil, Folha::Nenhuma))
        })
        .collect();
    let ifc = ifc_de_paredes(&paredes);
    let inicio = Instant::now();
    let c = converter_com(ifc, OpcoesDoRevit::ligadas());
    assert_eq!(c.aberturas.len(), 200, "{:?}", c.avisos.first());
    assert!(
        inicio.elapsed() < Duration::from_secs(30),
        "{:?}",
        inicio.elapsed()
    );
}

/// A parede foi para referência, e o motivo do vão em malha é o tamanho dela.
fn recusada_por_tamanho(c: &Conversao) {
    assert!(c.paredes.is_empty() && c.aberturas.is_empty());
    let texto = motivo_do_vao(c, &guid_do_vao_em_malha(0, 0));
    let motivo = MotivoReferencia::MalhaDoVaoComFacesDemais.to_string();
    assert!(texto.contains(&motivo), "{texto}");
}

fn em_texto(paredes: &[ParedeTeste]) -> String {
    String::from_utf8(ifc_de_paredes(paredes)).expect("texto")
}

#[test]
fn pontos_demais_num_registro_pequeno_sao_recusados() {
    // A malha é um bloco de oito pontos e seis faces; os outros pontos da lista nenhuma face usa.
    let com = |n: usize| {
        let mut m = furo(&FUNDO_PARA_CIMA, Folha::Nenhuma);
        m.pontos.resize(n, [1.0, 2.0, 3.0]);
        let ifc = em_texto(&[parede().com_malha(m)]);
        let lista = ifc.lines().find(|l| l.starts_with("#1000004="));
        assert!(lista.expect("lista").len() < 128 * 1024);
        converter_com(ifc.into_bytes(), OpcoesDoRevit::ligadas())
    };
    assert_eq!(com(1024).aberturas.len(), 1);
    recusada_por_tamanho(&com(1025));
}

#[test]
fn registro_inflado_e_recusado_mesmo_com_poucos_pontos() {
    // Espaços entre os pontos: a lista continua com dez, e o registro passa de 128 KiB.
    let com = |bytes: usize| {
        let ifc = em_texto(&[parede().com_malha(janela())]);
        let ifc = trocar(
            ifc,
            "#1000004=IFCCARTESIANPOINTLIST3D((",
            &format!("#1000004=IFCCARTESIANPOINTLIST3D(({}", " ".repeat(bytes)),
        );
        converter_com(ifc.into_bytes(), OpcoesDoRevit::ligadas())
    };
    assert_eq!(com(100 * 1024).aberturas.len(), 1);
    recusada_por_tamanho(&com(128 * 1024));
}

#[test]
fn os_bytes_da_malha_somam_por_vao() {
    // Uma face válida, inflada até 100 KiB, dentro do teto sozinha. Citada 300 vezes seriam 30 MiB por vão.
    let ifc = em_texto(&[parede().com_malha(janela())]);
    let inflada = trocar(
        ifc,
        "#1000100=IFCINDEXEDPOLYGONALFACE((",
        &format!(
            "#1000100=IFCINDEXEDPOLYGONALFACE(({}",
            " ".repeat(100 * 1024)
        ),
    );
    let c = converter_com(inflada.clone().into_bytes(), OpcoesDoRevit::ligadas());
    assert_eq!(c.aberturas.len(), 1, "{:?}", c.avisos);
    // Citada duas vezes, já passa do teto: o motivo é o tamanho, e não a malha aberta pela face repetida.
    for vezes in [2, 300] {
        let citada = trocar(
            inflada.clone(),
            ".T.,(#1000100",
            &format!(".T.,(#1000100{}", ",#1000100".repeat(vezes - 1)),
        );
        let c = converter_com(citada.into_bytes(), OpcoesDoRevit::ligadas());
        recusada_por_tamanho(&c);
    }
    // Vão que só encosta, com o mesmo item (de 70 KiB) duas vezes no corpo: o teto é do vão, e não do item.
    let encosta = furo(
        &[(100.0, 0.0), (900.0, 0.0), (900.0, 2100.0), (100.0, 2100.0)],
        Folha::Nenhuma,
    );
    let ifc = em_texto(&[parede().com_malha(encosta)]);
    let com = |bytes: usize| {
        let ifc = trocar(ifc.clone(), "'Tessellation',(", "'Tessellation',(#1000005,");
        let lista = "#1000004=IFCCARTESIANPOINTLIST3D((";
        let ifc = trocar(ifc, lista, &format!("{lista}{}", " ".repeat(bytes)));
        converter_com(ifc.into_bytes(), OpcoesDoRevit::ligadas())
    };
    assert_eq!(avisos(&com(0), "IR032"), 1);
    let c = com(70 * 1024);
    assert!(c.paredes.is_empty() && avisos(&c, "IR032") == 0);
}

#[test]
fn muitos_vaos_com_a_mesma_lista_gigante_sao_recusados() {
    // Cada vão tem a malha pequena e certa, e todos citam a mesma lista de dez pontos inflada até 1 MB. Lida em
    // cada um, a lista daria cem aberturas nativas; com o teto, nenhuma.
    let n = 100;
    let paredes: Vec<ParedeTeste> = (0..n)
        .map(|i| {
            parede()
                .em(0.0, 1000.0 * f64::from(i), 0.0)
                .com_malha(janela())
        })
        .collect();
    let com = |bytes: usize| {
        let mut ifc = trocar(
            em_texto(&paredes),
            "#1000004=IFCCARTESIANPOINTLIST3D((",
            &format!("#1000004=IFCCARTESIANPOINTLIST3D(({}", " ".repeat(bytes)),
        );
        for i in 1..n {
            let propria = format!("=IFCPOLYGONALFACESET(#{},", 1_000_004 + 10_000 * i);
            ifc = trocar(ifc, &propria, "=IFCPOLYGONALFACESET(#1000004,");
        }
        converter_com(ifc.into_bytes(), OpcoesDoRevit::ligadas())
    };
    assert_eq!(com(0).aberturas.len(), 100);
    let c = com(1024 * 1024);
    assert!(c.paredes.is_empty() && c.aberturas.is_empty());
    let motivo = MotivoReferencia::MalhaDoVaoComFacesDemais.to_string();
    for i in 0..100 {
        assert!(motivo_do_vao(&c, &guid_do_vao_em_malha(i, 0)).contains(&motivo));
    }
}

/// Vão que vai de y0 a y1 na espessura e de x0 a x1 no comprimento, com 2.100 mm de altura.
fn vao(x: (f64, f64), y: (f64, f64), folha: Folha) -> VaoTeste {
    VaoTeste {
        centro: ((x.0 + x.1) / 2.0, (y.0 + y.1) / 2.0),
        medidas: (x.1 - x.0, y.1 - y.0),
        z: 0.0,
        altura: 2100.0,
        folha,
    }
}

#[test]
fn vao_vazio_que_so_encosta_e_ignorado_com_aviso() {
    let em_malha = furo(
        &[(100.0, 0.0), (900.0, 0.0), (900.0, 2100.0), (100.0, 2100.0)],
        Folha::Nenhuma,
    );
    let casos = [
        (
            "face de cima",
            parede().com_vao(vao((1000.0, 1100.0), (100.0, 900.0), Folha::Nenhuma)),
        ),
        (
            "face de baixo",
            parede().com_vao(vao((1000.0, 1100.0), (-900.0, -100.0), Folha::Nenhuma)),
        ),
        (
            "entra 0,05 mm",
            parede().com_vao(vao((1000.0, 1100.0), (99.95, 900.0), Folha::Nenhuma)),
        ),
        (
            "ponta",
            parede().com_vao(vao((4000.0, 4900.0), (-500.0, 500.0), Folha::Nenhuma)),
        ),
        ("em malha", parede().com_malha(em_malha)),
    ];
    for (caso, p) in casos {
        let c = ligada(std::slice::from_ref(&p));
        unica(&c);
        assert!(c.aberturas.is_empty(), "{caso}");
        let a: Vec<_> = c.avisos.iter().filter(|a| a.codigo == "IR032").collect();
        assert_eq!(a.len(), 1, "{caso}: {:?}", c.avisos);
        assert!(
            a[0].global_id
                .as_deref()
                .is_some_and(|g| g.starts_with("1VaoDoEixo_"))
        );
        assert_eq!((avisos(&c, "IR007"), avisos(&c, "IR018")), (0, 0), "{caso}");
        let k = &c.relatorio.contagens["IFCOPENINGELEMENT"];
        assert_eq!(
            (k.lidos, k.nativos, k.para_referencia, k.ignorados),
            (1, 0, 0, 1),
            "{caso}"
        );
        // Desligada, leva a parede.
        let c = converter_com(ifc_de_paredes(&[p]), sem_os_furos());
        assert!(c.paredes.is_empty() && avisos(&c, "IR032") == 0, "{caso}");
    }
}

#[test]
fn vao_que_corta_um_pouco_que_tem_folha_ou_que_esta_longe_continua_levando_a_parede() {
    let porta = Folha::Porta("SINGLE_SWING_LEFT", 0.0);
    for (caso, v) in [
        (
            "entra 0,2 mm",
            vao((1000.0, 1100.0), (99.8, 900.0), Folha::Nenhuma),
        ),
        (
            "nicho de 50 mm",
            vao((1000.0, 1700.0), (50.0, 310.0), Folha::Nenhuma),
        ),
        (
            "passa da ponta",
            vao((3500.0, 4400.0), (-100.0, 100.0), Folha::Nenhuma),
        ),
        (
            "afastado 0,2 mm",
            vao((1000.0, 1100.0), (100.2, 900.0), Folha::Nenhuma),
        ),
        (
            "afastado 30 mm",
            vao((4030.0, 4900.0), (100.0, 900.0), Folha::Nenhuma),
        ),
        ("com porta", vao((1000.0, 1100.0), (100.0, 900.0), porta)),
        (
            "com janela",
            vao((1000.0, 1100.0), (100.0, 900.0), Folha::Janela),
        ),
    ] {
        let c = ligada(&[parede().com_vao(v)]);
        assert!(c.paredes.is_empty(), "{caso}");
        assert_eq!((avisos(&c, "IR018"), avisos(&c, "IR032")), (1, 0), "{caso}");
        assert_eq!(avisos(&c, "IR007"), 1, "{caso}");
    }
}

#[test]
fn quem_so_encosta_nao_segura_a_parede_que_cai_por_outro_vao() {
    let c = ligada(&[parede()
        .com_vao(vao((1000.0, 1100.0), (100.0, 900.0), Folha::Nenhuma))
        .com_vao(vao((2000.0, 2700.0), (50.0, 310.0), Folha::Nenhuma))
        .com_malha(janela())]);
    assert!(c.paredes.is_empty() && c.aberturas.is_empty());
    // O aviso só sai para a parede que ficou nativa. Na que caiu, o vão vai com ela, como os nativos.
    assert_eq!((avisos(&c, "IR018"), avisos(&c, "IR032")), (1, 0));
    assert!(
        motivo_do_vao(&c, "1VaoDoEixo_00000000000")
            .contains(&MotivoReferencia::ParedeHospedeiraNaoNativa.to_string())
    );
}

/// Parede de 200 mm com o eixo de 0 a 4.000 e as pontas dadas: quanto cada uma passa do eixo em cada face
/// (y = -100 e y = 100).
fn de_pontas(inicio: [f64; 2], fim: [f64; 2]) -> ParedeTeste {
    ParedeTeste {
        contorno: vec![
            (-inicio[0], -100.0),
            (4000.0 + fim[0], -100.0),
            (4000.0 + fim[1], 100.0),
            (-inicio[1], 100.0),
        ],
        ..parede()
    }
}

#[test]
fn na_ponta_obliqua_encostar_no_fim_do_comprimento_nao_basta() {
    // O comprimento para no meio do corte de 45 graus, e a parede vai 100 mm além na face de cima: o vão de
    // 4.000 a 4.900 tira dela um triângulo de 100 x 100 mm.
    let (reta, corte) = ([0.0, 0.0], [-100.0, 100.0]);
    let no_fim = vao((4000.0, 4900.0), (-500.0, 500.0), Folha::Nenhuma);
    let no_inicio = vao((-900.0, 0.0), (-500.0, 500.0), Folha::Nenhuma);
    // Degrau no fim (a camada de baixo acaba 150 mm antes) e corte no início; e o contrário.
    let degrau_no_fim = ParedeTeste {
        contorno: vec![
            (100.0, -100.0),
            (3850.0, -100.0),
            (3850.0, -80.0),
            (4000.0, -80.0),
            (4000.0, 100.0),
            (-100.0, 100.0),
        ],
        ..parede()
    };
    let degrau_no_inicio = ParedeTeste {
        contorno: degrau_no_fim
            .contorno
            .iter()
            .rev()
            .map(|(x, y)| (4000.0 - x, *y))
            .collect(),
        ..parede()
    };
    for (caso, p, v) in [
        ("fim", de_pontas(reta, corte), no_fim),
        ("início", de_pontas(corte, reta), no_inicio),
        ("degrau no início", degrau_no_inicio.clone(), no_fim),
        ("degrau no fim", degrau_no_fim.clone(), no_inicio),
    ] {
        // Sem o vão, a parede entra, com o eixo de 4.000.
        let c = ligada(std::slice::from_ref(&p));
        assert!(perto(comprimento(unica(&c)), 4000.0), "{caso}");
        let c = ligada(&[p.com_vao(v)]);
        assert!(c.paredes.is_empty(), "{caso}");
        assert_eq!((avisos(&c, "IR018"), avisos(&c, "IR032")), (1, 0), "{caso}");
    }
    // Encostar na espessura ou na altura continua bastando.
    let em_cima = VaoTeste {
        z: 2700.0,
        ..vao((1000.0, 1800.0), (-100.0, 100.0), Folha::Nenhuma)
    };
    let embaixo = VaoTeste {
        z: -2100.0,
        ..em_cima
    };
    for (caso, p) in [
        ("reta", parede()),
        ("corte no fim", de_pontas(reta, corte)),
        ("corte no início", de_pontas(corte, reta)),
        ("degrau no fim", degrau_no_fim),
        ("degrau no início", degrau_no_inicio),
    ] {
        for (onde, v) in [
            (
                "face de cima",
                vao((1000.0, 1800.0), (100.0, 900.0), Folha::Nenhuma),
            ),
            (
                "face de baixo",
                vao((1000.0, 1800.0), (-900.0, -100.0), Folha::Nenhuma),
            ),
            ("topo", em_cima),
            ("base", embaixo),
        ] {
            let c = ligada(&[p.clone().com_vao(v)]);
            unica(&c);
            assert_eq!(
                (avisos(&c, "IR018"), avisos(&c, "IR032")),
                (0, 1),
                "{caso}, {onde}"
            );
        }
        // Entrando 0,2 mm pelo topo ou pela base, corta.
        for z in [2699.8, -2099.8] {
            let c = ligada(&[p.clone().com_vao(VaoTeste { z, ..em_cima })]);
            assert!(c.paredes.is_empty(), "{caso}, {z}");
        }
    }
}

#[test]
fn furo_em_malha_no_trecho_do_degrau_segue_a_regra_dele() {
    // No fim, a camada da face de baixo (20 mm) acaba 150 mm antes das outras.
    let em_degrau = ParedeTeste {
        contorno: vec![
            (0.0, -100.0),
            (2850.0, -100.0),
            (2850.0, -80.0),
            (3000.0, -80.0),
            (3000.0, 100.0),
            (0.0, 100.0),
        ],
        ..parede()
    };
    let no_fim = |y0: f64| {
        let perfil = [
            (y0, 900.0),
            (20.0, 900.0),
            (120.0, 840.0),
            (120.0, 2100.0),
            (y0, 2100.0),
        ];
        let m = MalhaTeste::prisma(&perfil, 2500.0, 2950.0, Folha::Janela);
        ligada(&[em_degrau.clone().com_malha(m)])
    };
    // Atravessa a espessura cheia: nativo no lugar do arquivo, com os dois avisos.
    let c = no_fim(-150.0);
    assert!(medidas(unica_abertura(&c), (2500.0, 450.0, 1200.0, 900.0)));
    assert_eq!((avisos(&c, "IR030"), avisos(&c, "IR031")), (1, 1));
    // Só a camada que existe ali: não atravessa a parede reta.
    let c = no_fim(-80.0);
    assert!(c.paredes.is_empty());
    assert!(
        motivo_do_vao(&c, &guid_do_vao_em_malha(0, 0))
            .contains(&MotivoReferencia::VaoNaoAtravessa.to_string())
    );
    assert_eq!((avisos(&c, "IR030"), avisos(&c, "IR031")), (0, 0));
}

#[test]
fn trazer_de_novo_nao_muda_nada() {
    let c = ligada(&[
        parede().com_malha(janela()),
        parede().em(0.0, 5000.0, 0.0).com_vao(vao(
            (1000.0, 1100.0),
            (100.0, 900.0),
            Folha::Nenhuma,
        )),
    ]);
    assert_eq!((c.paredes.len(), c.aberturas.len()), (2, 1));
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| aplicar_em_memoria(&c, tx))
        .expect("importar");
    assert!(c.comparar(&projeto).nada_a_aplicar());
}

/// Num IFC comum, se alguém ligar: nos arquivos do corpus público nenhuma parede nem abertura muda.
#[test]
fn ligada_no_corpus_publico_nao_muda_nada() {
    for caminho in arquivos_publicos() {
        let ifc = std::fs::read(&caminho).expect("ler");
        let com = converter_com(ifc.clone(), OpcoesDoRevit::ligadas());
        let sem = converter_com(ifc, sem_os_furos());
        assert_eq!(com.paredes, sem.paredes, "{caminho:?}");
        assert_eq!(com.aberturas, sem.aberturas, "{caminho:?}");
        assert_eq!(com.avisos, sem.avisos, "{caminho:?}");
    }
}

/// O furo de porta com a marca do giro no pé, como o Revit grava: o perfil `(x, z)` com a marca de `altura` mm
/// que passa 20 mm de cada lado do vão de `dx + 1000` a `dx + 1800`, levado de y = -150 a y = 150 (as faces da
/// `parede()` estão em -100 e 100). `subir` sobe o furo inteiro.
fn porta_com_marca(folha: Folha, subir: f64, altura: f64, dx: f64) -> MalhaTeste {
    let perfil = [
        (980.0, 0.0),
        (1820.0, 0.0),
        (1820.0, altura),
        (1800.0, altura),
        (1800.0, 2100.0),
        (1000.0, 2100.0),
        (1000.0, altura),
        (980.0, altura),
    ];
    let n = perfil.len();
    let pontos = [-150.0, 150.0]
        .iter()
        .flat_map(|y| perfil.iter().map(move |(x, z)| [x + dx, *y, z + subir]))
        .collect();
    let mut faces = vec![(0..n).collect(), (n..2 * n).rev().collect()];
    faces.extend((0..n).map(|i| {
        let j = (i + 1) % n;
        vec![j, i, i + n, j + n]
    }));
    MalhaTeste {
        pontos,
        faces,
        em_triangulos: false,
        folha,
    }
}

/// GlobalId da porta que preenche a malha `k` da parede `i` (`1Porta_____` e `i * 100 + 50 + k`, como a janela).
const GUID_DA_PORTA: &str = "1Porta_____00000000050";

fn avisos_ir035(c: &Conversao) -> Vec<&leitor_ifc::AvisoIfc> {
    c.avisos.iter().filter(|a| a.codigo == "IR035").collect()
}

#[test]
fn a_porta_com_a_marca_do_giro_entra_editavel_com_o_aviso() {
    let porta = porta_com_marca(Folha::Porta("SINGLE_SWING_LEFT", 0.0), 0.0, 1.0, 0.0);
    let c = ligada(&[parede().com_malha(porta)]);
    unica(&c);
    let a = unica_abertura(&c);
    assert_eq!(a.tipo, TipoAbertura::Porta);
    assert!(medidas(a, (1000.0, 800.0, 2100.0, 0.0)), "{a:?}");
    assert!(c.peitoris_simplificados.is_empty());

    let [m] = &c.marcas_do_giro[..] else {
        panic!("{:?}", c.marcas_do_giro);
    };
    assert_eq!((m.abertura, m.parede), (c.aberturas[0].0, c.paredes[0].0));
    assert_eq!(m.global_id, GUID_DA_PORTA);
    assert!(
        perto(m.altura_mm, 1.0) && perto(m.alem_da_lateral_mm, 20.0),
        "{m:?}"
    );

    let [aviso] = &avisos_ir035(&c)[..] else {
        panic!("{:?}", c.avisos);
    };
    assert_eq!(aviso.global_id.as_deref(), Some(GUID_DA_PORTA));
    assert_eq!(aviso.nome.as_deref(), Some("Porta"));
    assert!(
        aviso.texto.contains("1.0 mm") && aviso.texto.contains("20 mm"),
        "{}",
        aviso.texto
    );
}

#[test]
fn so_a_porta_com_a_marca_entra_e_janela_ou_vao_vazio_vao_para_referencia() {
    for folha in [Folha::Janela, Folha::Nenhuma] {
        let c = ligada(&[parede().com_malha(porta_com_marca(folha, 0.0, 1.0, 0.0))]);
        assert!(c.paredes.is_empty(), "{folha:?}: {:?}", c.avisos);
        assert!(c.marcas_do_giro.is_empty());
        assert_eq!(avisos_ir035(&c).len(), 0, "{folha:?}");
    }
}

#[test]
fn marca_do_giro_com_o_pe_acima_do_piso_vai_para_referencia() {
    let porta = porta_com_marca(Folha::Porta("SINGLE_SWING_LEFT", 0.0), 500.0, 1.0, 0.0);
    let c = ligada(&[parede().com_malha(porta)]);
    assert!(c.paredes.is_empty(), "{:?}", c.avisos);
    assert!(c.marcas_do_giro.is_empty());
    assert_eq!(avisos_ir035(&c).len(), 0);
}

#[test]
fn com_a_opcao_desligada_a_marca_do_giro_vai_para_referencia() {
    let porta = porta_com_marca(Folha::Porta("SINGLE_SWING_LEFT", 0.0), 0.0, 1.0, 0.0);
    let c = converter_com(ifc_de_paredes(&[parede().com_malha(porta)]), sem_os_furos());
    assert!(c.paredes.is_empty() && c.marcas_do_giro.is_empty());
    assert_eq!(avisos_ir035(&c).len(), 0);
}

#[test]
fn parede_que_cai_por_outro_vao_ruim_nao_tem_aviso_de_marca() {
    // A segunda porta tem a marca de 1,2 mm: é recusada, e a parede inteira vai para referência.
    let boa = porta_com_marca(Folha::Porta("SINGLE_SWING_LEFT", 0.0), 0.0, 1.0, 0.0);
    let ruim = porta_com_marca(Folha::Porta("SINGLE_SWING_LEFT", 0.0), 0.0, 1.2, 2000.0);
    let c = ligada(&[parede().com_malha(boa).com_malha(ruim)]);
    assert!(c.paredes.is_empty(), "{:?}", c.avisos);
    assert!(c.marcas_do_giro.is_empty());
    assert_eq!(avisos_ir035(&c).len(), 0);
}

/// A `parede()` começa em x = 0. Com `dx` = -990 o vão vai de 10 a 810 mm, e a marca de -10 a 830 mm: ela passa
/// 10 mm da ponta da parede, e 20 mm da lateral do vão (`alem_da_lateral_mm`, como nos outros testes).
#[test]
fn a_marca_que_passa_da_ponta_da_parede_nao_barra_a_porta() {
    let porta = porta_com_marca(Folha::Porta("SINGLE_SWING_LEFT", 0.0), 0.0, 1.0, -990.0);
    let c = ligada(&[parede().com_malha(porta)]);
    unica(&c);
    let a = unica_abertura(&c);
    assert_eq!(a.tipo, TipoAbertura::Porta);
    assert!(medidas(a, (10.0, 800.0, 2100.0, 0.0)), "{a:?}");
    assert!(c.peitoris_simplificados.is_empty());

    let [m] = &c.marcas_do_giro[..] else {
        panic!("{:?}", c.marcas_do_giro);
    };
    assert!(
        perto(m.altura_mm, 1.0) && perto(m.alem_da_lateral_mm, 20.0),
        "{m:?}"
    );
    let [_] = &avisos_ir035(&c)[..] else {
        panic!("{:?}", c.avisos);
    };
}

/// Duas portas vizinhas, com 30 mm entre os vãos: `dx` = 0 é o vão de 1000 a 1800 mm, e `dx` = 830 é o de 1830
/// a 2630 mm. As marcas de 20 mm de cada uma se cruzam (a primeira vai de 980 a 1820 mm, a segunda de 1810 a
/// 2650 mm). As duas entram, e a parede segue nativa.
#[test]
fn duas_portas_vizinhas_com_as_marcas_cruzadas_entram_as_duas() {
    let primeira = porta_com_marca(Folha::Porta("SINGLE_SWING_LEFT", 0.0), 0.0, 1.0, 0.0);
    let segunda = porta_com_marca(Folha::Porta("SINGLE_SWING_LEFT", 0.0), 0.0, 1.0, 830.0);
    let c = ligada(&[parede().com_malha(primeira).com_malha(segunda)]);
    unica(&c);
    assert_eq!(c.aberturas.len(), 2, "{:?}", c.avisos);
    let mut abertas: Vec<&Abertura> = c.aberturas.iter().map(|(_, a)| a).collect();
    abertas.sort_by(|a, b| a.posicao.total_cmp(&b.posicao));
    assert!(
        medidas(abertas[0], (1000.0, 800.0, 2100.0, 0.0)),
        "{:?}",
        abertas[0]
    );
    assert!(
        medidas(abertas[1], (1830.0, 800.0, 2100.0, 0.0)),
        "{:?}",
        abertas[1]
    );
    assert_eq!(c.marcas_do_giro.len(), 2, "{:?}", c.marcas_do_giro);
    assert_eq!(avisos_ir035(&c).len(), 2, "{:?}", c.avisos);
}
