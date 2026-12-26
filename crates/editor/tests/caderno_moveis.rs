//! Caderno dos móveis (D8, M5b, parte 2a) com o motor: para todo ponto de partida, o móvel sai com a
//! folha e a escala automáticas que a regra escolhe (conferidas por força bruta), as janelas ficam na
//! área útil sem se sobrepor, cada prancha leva um móvel só, e um passo de desfazer volta ao projeto
//! de antes. Os móveis são os de `marcenaria_interna.rs` (catálogo e pedido), com dados inventados.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use arquivo::{Abertura, Configuracao as ConfigArquivo, Documento};

use cad2d::caderno::{
    DadosDoCarimboDoCaderno, EscalaPedida, FolhaPedida, OpcoesDoCaderno, OpcoesDoCadernoDosMoveis,
    PlanoDoCadernoDosMoveis, SelecaoDeMoveis, TipoDeCaderno, TipoDePendencia,
    aplicar_caderno_dos_moveis, caderno_da_prancha, gerar_caderno_dos_moveis,
    marcar_prancha_editada,
};
use cad2d::exibicao::{FormaPrimitiva, OpcoesExibicao};
use cad2d::prancha::{
    CacheDeVistas, IdentidadeDoProjeto, OpcoesDaPrancha, VersaoDoModelo, gerar_vista,
    montar_prancha,
};
use cad2d::saida::pdf::OpcoesDoPdf;
use cad2d::vistas::{
    EtiquetasDeComodo, LimitesDaVista, ParametrosVista, gerar_detalhe_de_marcenaria,
};
use catalogo::CatalogoDaEmpresa;
use editor::{PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Chapa, ConteudoDaMarcenaria, DefinicaoDeVista, Face, Forma2D, FormatoDaPrancha, Historico, Id,
    ItemFerragem, MargensDaPrancha, Material, Medida, Movel, Nivel, Orientacao, OrigemUsinagem,
    Prancha, Projeto, RegraFuracao, SerieDePapel, TipoDaVista, TipoMaterial, Usinagem,
};

fn chapa_em_decimos(codigo: &str, nome: &str, decimos: i32, veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(decimos),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: veio,
            refilo: Medida::ZERO,
        },
        cor: Some([200, 200, 200]),
        textura: None,
        aparencia: None,
    }
}

fn fita(codigo: &str) -> Material {
    Material {
        nome: "Fita branca".into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: Medida::de_decimos(220),
            espessura: Medida::de_um(450),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: codigo.into(),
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

/// O catálogo: caixa de 18 e de 15,5 mm, fundo de 6 mm, frente e fita. Com `cabideiro`, o tubo e o
/// suporte também.
fn catalogo(cabideiro: bool) -> CatalogoDaEmpresa {
    let mut itens = vec![
        item("MINIFIX", RegraFuracao::minifix()),
        item("CAVILHA", RegraFuracao::cavilha()),
        item("SUPORTE", RegraFuracao::suporte_prateleira()),
        item("DOB-35", RegraFuracao::dobradica_caneco()),
        item("PUX-128", RegraFuracao::puxador()),
        item("COR-45", RegraFuracao::corredica_telescopica()),
        item("PIS-80", RegraFuracao::pistao()),
        item("TRILHO-2", RegraFuracao::trilho()),
        item("ROLDANA", RegraFuracao::sem_usinagem()),
        item("LIGACAO", RegraFuracao::dobradica_de_ligacao()),
        item("CARROSSEL", RegraFuracao::carrossel()),
        item("CANTO-MAGICO", RegraFuracao::canto_magico()),
    ];
    if cabideiro {
        itens.push(item("TUBO", RegraFuracao::tubo_cabideiro()));
        itens.push(item("SUP-CAB", RegraFuracao::suporte_cabideiro()));
    }
    CatalogoDaEmpresa {
        materiais: vec![
            chapa_em_decimos("MDF-B18", "MDF Branco 18", 180, false),
            chapa_em_decimos("MDF-B155", "MDF Branco 15,5", 155, false),
            chapa_em_decimos("MDF-B06", "MDF Branco 6", 60, false),
            chapa_em_decimos("MDF-M18", "MDF Madeirado 18", 180, true),
            fita("FITA-B"),
        ],
        itens,
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido(partida: PontoDePartida, material_caixa: &str) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida,
        nome: None,
        ambiente: None,
        material_caixa: material_caixa.into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-M18".into(),
        fita_caixa: Some("FITA-B".into()),
        fita_frente: Some("FITA-B".into()),
        minifix: Some("MINIFIX".into()),
        cavilha: Some("CAVILHA".into()),
        parafuso: None,
        suporte_prateleira: Some("SUPORTE".into()),
        dobradica: Some("DOB-35".into()),
        puxador: Some("PUX-128".into()),
        pistao: Some("PIS-80".into()),
        corredica: Some("COR-45".into()),
        trilho: Some("TRILHO-2".into()),
        ligacao: Some("LIGACAO".into()),
        ferragem_de_canto: match partida.ferragem_de_canto() {
            Some(modelo::TipoFerragemDeCanto::CantoMagico) => Some("CANTO-MAGICO".into()),
            Some(_) => Some("CARROSSEL".into()),
            None => None,
        },
        roldanas: Some("ROLDANA".into()),
        larguras: [None; 3],
    }
}

fn montar(partida: PontoDePartida, material_caixa: &str, cabideiro: bool) -> (Sessao, Id<Movel>) {
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(partida, material_caixa), &catalogo(cabideiro))
        .expect("móvel de partida");
    (s, m)
}

/// Uma folha da série, na paisagem.
fn folha(serie: SerieDePapel) -> FormatoDaPrancha {
    FormatoDaPrancha::Normalizado {
        serie,
        orientacao: Orientacao::Paisagem,
    }
}

/// A caixa (mm do modelo) de uma vista de marcenaria na escala `den`, com os parâmetros da prancha.
fn caixa_em(
    p: &Projeto,
    m: Id<Movel>,
    conteudo: ConteudoDaMarcenaria,
    den: u32,
) -> Option<[f64; 4]> {
    let params = ParametrosVista {
        escala: f64::from(den),
        limites: LimitesDaVista::default(),
        titulo: false,
        etiquetas: EtiquetasDeComodo::Ambiente,
        baloes: true,
        ..ParametrosVista::default()
    };
    let vista = gerar_detalhe_de_marcenaria(p, m, conteudo, &params);
    caixa_da_janela_em(&vista.documento, conteudo, den)
}

/// A caixa (mm do modelo) da janela de uma vista de marcenaria na escala `den` (M5b 2e): o desenho que a
/// exibição monta, com as cotas e os textos pelo tamanho real, mais a folga da janela (2 mm em cima e dos
/// lados, 14 embaixo: os 2 mm e o título de 12 mm; quadros: nenhuma), em mm de papel vezes `den`.
/// Conta feita aqui, sem a do caderno.
fn caixa_da_janela_em(
    documento: &modelo::Documento2D,
    conteudo: ConteudoDaMarcenaria,
    den: u32,
) -> Option<[f64; 4]> {
    let (mn, mx) =
        cad2d::exibicao::Exibicao::montar(documento, &cad2d::exibicao::OpcoesExibicao::default())
            .limites()?;
    let d = f64::from(den);
    let (em_cima, lados, embaixo) = match conteudo {
        ConteudoDaMarcenaria::QuadroDePecas { .. }
        | ConteudoDaMarcenaria::QuadroDeFerragens { .. } => (0.0, 0.0, 0.0),
        _ => (2.0, 2.0, 14.0),
    };
    Some([
        mn.x - lados * d,
        mn.y - embaixo * d,
        mx.x + lados * d,
        mx.y + em_cima * d,
    ])
}

/// Se a caixa da janela cabe, sozinha, numa folha, na escala `den`: a conta da prancha, escrita aqui de
/// novo. Carimbo padrão de 52 mm; a área útil tira 5 mm da borda, a janela já leva o título dentro dela,
/// e o fundo fica 5 mm acima do topo do carimbo.
fn cabe_pela_regra(caixa: [f64; 4], den: u32, folha: FormatoDaPrancha) -> bool {
    let d = f64::from(den);
    let w = (caixa[2] - caixa[0]) / d;
    let h = (caixa[3] - caixa[1]) / d;
    let (larg, alt) = folha.dimensoes();
    let m = MargensDaPrancha::nbr_10068(&folha);
    let x0 = m.esquerda + 5.0;
    let x1 = larg - m.direita - 5.0;
    let fundo = m.inferior + 52.0 + 5.0;
    let topo = alt - m.superior - 5.0;
    w <= x1 - x0 && topo - h >= fundo
}

/// As três vistas de escala automática do trecho 0.
fn conteudos_automaticos() -> [ConteudoDaMarcenaria; 3] {
    [
        ConteudoDaMarcenaria::Externa,
        ConteudoDaMarcenaria::Interna { trecho: 0 },
        ConteudoDaMarcenaria::Corte {
            trecho: 0,
            posicao: None,
        },
    ]
}

/// O esperado para o móvel: a menor folha em que alguma escala da faixa 1:10 a 1:25 serve a todas as
/// três vistas, com a maior escala que serve nela; senão a maior folha com as escalas depois do piso.
/// `(folha, denominador, veio_de_fallback)`.
fn esperado(p: &Projeto, m: Id<Movel>) -> (FormatoDaPrancha, u32, bool) {
    let folhas = [
        folha(SerieDePapel::A3),
        folha(SerieDePapel::A2),
        folha(SerieDePapel::A1),
    ];
    let serve = |f: FormatoDaPrancha, d: u32| {
        conteudos_automaticos()
            .iter()
            .all(|c| caixa_em(p, m, *c, d).is_none_or(|k| cabe_pela_regra(k, d, f)))
    };
    for f in folhas {
        for d in [10u32, 20, 25] {
            if serve(f, d) {
                return (f, d, false);
            }
        }
    }
    let maior = folha(SerieDePapel::A1);
    for d in [50u32, 75, 100, 200, 500] {
        if serve(maior, d) {
            return (maior, d, true);
        }
    }
    (maior, 500, false)
}

fn plano(p: &Projeto) -> PlanoDoCadernoDosMoveis {
    gerar_caderno_dos_moveis(
        p,
        &OpcoesDoCadernoDosMoveis::default(),
        &SelecaoDeMoveis::Todos,
        &DadosDoCarimboDoCaderno::default(),
    )
}

/// Regra 20, em todo ponto de partida: a folha e a escala das vistas automáticas são as que a conta
/// por força bruta dá (a menor folha que serve, a maior escala que serve nela), e o aviso de descida
/// de escala sai só no caso de fallback.
#[test]
fn todo_ponto_de_partida_segue_a_regra_de_folha_e_escala() {
    for partida in PontoDePartida::TODOS {
        let (s, m) = montar(partida, "MDF-B18", false);
        let p = s.projeto();
        let (folha_esp, den_esp, fallback) = esperado(p, m);
        let pl = plano(p);
        let da_mesa: Vec<u32> = pl
            .plano
            .vistas
            .iter()
            .take(3)
            .map(|v| v.definicao.escala.denominador())
            .collect();
        assert!(
            da_mesa.iter().all(|d| *d == den_esp),
            "{partida:?}: {da_mesa:?} != {den_esp}"
        );
        for pr in pl.plano.pranchas.iter().skip(1) {
            if pr.vistas_indices.iter().any(|&i| i < 3) {
                assert_eq!(pr.formato, folha_esp, "{partida:?}");
            }
        }
        assert_eq!(
            pl.plano
                .avisos
                .iter()
                .any(|a| a.contains("a escala desceu")),
            fallback,
            "{partida:?}: {:?}",
            pl.plano.avisos
        );
    }
}

/// Todos os pontos de partida num projeto só: as janelas ficam na área útil, sem se sobrepor, e a
/// escala gravada depois de aplicar é a do plano; cada prancha leva um móvel só; o índice é a
/// primeira prancha e não tem móvel.
#[test]
fn todos_os_pontos_juntos_cabem_sem_sobrepor_e_um_movel_por_prancha() {
    let mut s = Sessao::nova();
    let mut ids = Vec::new();
    let catalogo = catalogo(false);
    for partida in PontoDePartida::TODOS {
        let m = s
            .inserir_movel_de_partida(&pedido(partida, "MDF-B18"), &catalogo)
            .expect("móvel de partida");
        ids.push(m);
    }
    let mut p = s.projeto().clone();
    let pl = plano(&p);
    let res = aplicar_caderno_dos_moveis(&mut p, &pl).expect("aplicar").0;
    assert_eq!(res.pranchas_criadas.len(), pl.plano.pranchas.len());

    for (k, pr) in pl.plano.pranchas.iter().enumerate() {
        let id = res.pranchas_criadas[k];
        let prancha = p.obter(id).expect("prancha");
        let (larg, alt) = prancha.formato.dimensoes();
        let m = MargensDaPrancha::nbr_10068(&prancha.formato);
        let (x0, x1) = (m.esquerda + 5.0, larg - m.direita - 5.0);
        let fundo = m.inferior + 52.0 + 5.0;
        let topo = alt - m.superior - 5.0;
        let mut janelas = Vec::new();
        if let Some((_, des)) = p.vista().desenho_da_prancha(id) {
            for f in &des.documento.folhas {
                for e in &f.entidades {
                    if let Forma2D::Janela(j) = &e.forma {
                        janelas.push((j.centro.x, j.centro.y, j.largura, j.altura));
                    }
                }
            }
        }
        // A folga de 0,01 mm que `janelas_em_linhas` põe em cada janela.
        let tol = 0.01;
        for &(cx, cy, w, h) in &janelas {
            assert!(
                cx - w / 2.0 >= x0 - tol && cx + w / 2.0 <= x1 + tol,
                "x fora da área útil em {}",
                pr.nome
            );
            assert!(
                cy - h / 2.0 >= fundo - tol && cy + h / 2.0 <= topo + tol,
                "y fora da área útil em {}",
                pr.nome
            );
        }
        for (a, ja) in janelas.iter().enumerate() {
            for jb in janelas.iter().skip(a + 1) {
                let sobrepoe = (ja.0 - jb.0).abs() < (ja.2 + jb.2) / 2.0 - 1e-6
                    && (ja.1 - jb.1).abs() < (ja.3 + jb.3) / 2.0 - 1e-6;
                assert!(!sobrepoe, "janelas sobrepostas em {}", pr.nome);
            }
        }
    }
    for (k, vp) in pl.plano.vistas.iter().enumerate() {
        let gravada = p
            .obter(res.vistas_criadas[k])
            .expect("vista")
            .escala
            .denominador();
        assert_eq!(
            gravada,
            vp.definicao.escala.denominador(),
            "{}",
            vp.definicao.nome
        );
    }

    // Um móvel só por prancha: cada prancha do plano aparece em, no máximo, um móvel.
    let mut onde: std::collections::BTreeMap<usize, usize> = std::collections::BTreeMap::new();
    for entrada in &pl.moveis {
        for &k in &entrada.pranchas {
            *onde.entry(k).or_insert(0) += 1;
        }
    }
    assert!(
        onde.values().all(|n| *n == 1),
        "prancha com mais de um móvel: {onde:?}"
    );
    assert_eq!(pl.plano.pranchas[0].nome, "Índice dos móveis");
    assert!(!onde.contains_key(&0), "o índice não leva móvel");
    assert_eq!(pl.moveis.len(), ids.len());
}

/// Um passo de desfazer: aplicar o caderno e desfazer o registro devolve o projeto ao de antes.
#[test]
fn um_passo_de_desfazer_volta_ao_projeto_de_antes() {
    let (s, _) = montar(PontoDePartida::TODOS[0], "MDF-B18", false);
    let antes = s.projeto().clone();
    let mut p = antes.clone();
    let pl = plano(&p);
    let (res, registro) = aplicar_caderno_dos_moveis(&mut p, &pl).expect("aplicar");
    assert!(!res.pranchas_criadas.is_empty());
    let mut historico = Historico::novo(10);
    historico.registrar(registro);
    historico.desfazer(&mut p).expect("desfazer");
    assert!(p == antes, "o desfazer devolve o projeto de antes");
}

// ---------------------------------------------------------------------------------------
// Sessão (M5b, parte 2d): prévia, geração, `saem` e `editadas_que_ficam`, erros, desfazer,
// regeração, nome com vírgula, mensagem, isolamento da arquitetura, medição e PDF.
// ---------------------------------------------------------------------------------------

/// Se as caixas (mm do modelo, na escala `den`) cabem lado a lado numa folha vazia: a conta do teste, com
/// 10 mm entre elas, a área útil (5 mm da borda) e o carimbo padrão de 52 mm, como `cabe_pela_regra`.
fn cabem_juntas(caixas: &[[f64; 4]], den: u32, folha: FormatoDaPrancha) -> bool {
    let d = f64::from(den);
    let (larg, alt) = folha.dimensoes();
    let m = MargensDaPrancha::nbr_10068(&folha);
    let x0 = m.esquerda + 5.0;
    let x1 = larg - m.direita - 5.0;
    let fundo = m.inferior + 52.0 + 5.0;
    let topo = alt - m.superior - 5.0;
    let largura: f64 = caixas.iter().map(|c| (c[2] - c[0]) / d).sum::<f64>()
        + 10.0 * (caixas.len().saturating_sub(1)) as f64;
    let altura = caixas
        .iter()
        .map(|c| (c[3] - c[1]) / d)
        .fold(0.0_f64, f64::max);
    largura <= x1 - x0 && topo - altura >= fundo
}

/// Item 4 da revisão 1 da parte B (o teste 4 do contrato 2a, na conta de verdade): em todo ponto de partida,
/// para cada trecho, se a interna e o corte cabem juntos numa folha vazia (a conta de `cabem_juntas`), saem
/// na mesma prancha. Conta quantos casos prova: sem nenhum, o teste não prova nada e falha.
#[test]
fn interna_e_corte_de_cada_trecho_saem_juntos_quando_cabem() {
    let mut provados = 0;
    for partida in PontoDePartida::TODOS {
        let (s, m) = montar(partida, "MDF-B18", false);
        let p = s.projeto();
        let pl = plano(p);
        let trechos = p
            .obter(m)
            .and_then(|mv| mv.receita.as_ref())
            .map_or(1, |r| r.trechos.len().max(1));
        for t in 0..trechos {
            let trecho = u8::try_from(t).expect("trecho");
            let interna = ConteudoDaMarcenaria::Interna { trecho };
            let corte = ConteudoDaMarcenaria::Corte {
                trecho,
                posicao: None,
            };
            let vista_de = |c: ConteudoDaMarcenaria| {
                pl.plano.vistas.iter().position(|v| {
                    matches!(
                        v.definicao.tipo,
                        TipoDaVista::DetalheDeMarcenaria { movel, conteudo }
                            if movel == m && conteudo == c
                    )
                })
            };
            let prancha_de = |i: usize| {
                pl.plano
                    .pranchas
                    .iter()
                    .position(|pr| pr.vistas_indices.contains(&i))
            };
            let (Some(vi), Some(vc)) = (vista_de(interna), vista_de(corte)) else {
                continue;
            };
            let (Some(pi), Some(pc)) = (prancha_de(vi), prancha_de(vc)) else {
                continue;
            };
            let den = pl.plano.vistas[vi].definicao.escala.denominador();
            let (Some(ca), Some(cc)) = (caixa_em(p, m, interna, den), caixa_em(p, m, corte, den))
            else {
                continue;
            };
            let folha = pl.plano.pranchas[pi].formato;
            if cabem_juntas(&[ca, cc], den, folha) {
                provados += 1;
                assert_eq!(
                    pi,
                    pc,
                    "{partida:?} trecho {t}: cabem juntas na folha {} e saíram nas pranchas {pi} e {pc}",
                    folha.rotulo()
                );
            }
        }
    }
    assert!(
        provados > 0,
        "nenhum caso em que a conta manda juntar: o teste não provou nada"
    );
}

/// Uma sessão com um móvel por ponto de partida dado (a caixa em MDF branco de 18).
fn sessao_com(partidas: &[PontoDePartida]) -> (Sessao, Vec<Id<Movel>>) {
    let mut s = Sessao::nova();
    let cat = catalogo(false);
    let ids = partidas
        .iter()
        .map(|p| {
            s.inserir_movel_de_partida(&pedido(*p, "MDF-B18"), &cat)
                .expect("móvel de partida")
        })
        .collect();
    (s, ids)
}

fn opcoes() -> OpcoesDoCadernoDosMoveis {
    OpcoesDoCadernoDosMoveis::default()
}

fn sel_todos() -> SelecaoDeMoveis {
    SelecaoDeMoveis::Todos
}

fn sel(ids: &[Id<Movel>]) -> SelecaoDeMoveis {
    SelecaoDeMoveis::Alguns(ids.iter().copied().collect::<BTreeSet<_>>())
}

fn json(p: &Projeto) -> String {
    serde_json::to_string(p).expect("o projeto vira JSON")
}

/// As pranchas do caderno dos móveis do projeto, com o `Id` e o nome.
fn pranchas_dos_moveis(p: &Projeto) -> Vec<(Id<Prancha>, String)> {
    p.pranchas()
        .iter()
        .filter(|(_, pr)| caderno_da_prancha(&pr.carimbo) == Some(TipoDeCaderno::Marcenaria))
        .map(|(id, pr)| (id, pr.nome.clone()))
        .collect()
}

fn id_da_prancha(p: &Projeto, nome: &str) -> Id<Prancha> {
    p.pranchas()
        .iter()
        .find(|(_, pr)| pr.nome == nome)
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("prancha {nome} não existe"))
}

/// A escala que o carimbo mostra, como a prévia a lê.
fn escala_gravada(p: &Projeto, id: Id<Prancha>) -> String {
    modelo::valores_automaticos(p.vista(), id, "")
        .and_then(|campos| {
            campos
                .into_iter()
                .find(|(c, _)| *c == modelo::CampoAutomatico::EscalaDasVistas)
                .map(|(_, v)| v)
        })
        .unwrap_or_default()
}

/// A prévia diz o que a geração cria (nome, folha, escala, vistas) e não muda o projeto nem o histórico.
#[test]
fn previa_igual_ao_gerado_e_nao_muda_projeto_nem_historico() {
    let (mut s, _) = sessao_com(&PontoDePartida::TODOS[..3]);
    let json_antes = json(s.projeto());
    let historico_antes = (s.pode_desfazer(), s.pode_refazer());

    let previa = s
        .previa_do_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("prévia");
    assert_eq!(json(s.projeto()), json_antes, "a prévia não muda o projeto");
    assert_eq!(
        (s.pode_desfazer(), s.pode_refazer()),
        historico_antes,
        "a prévia não entra no histórico"
    );
    assert!(!previa.pranchas.is_empty());
    assert_eq!((previa.saem, previa.editadas_que_ficam), (0, 0));

    let gerado = s
        .gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("gera");
    assert_eq!(previa.pranchas.len(), gerado.pranchas_criadas.len());
    for (linha, id) in previa.pranchas.iter().zip(&gerado.pranchas_criadas) {
        let p = s.projeto().obter(*id).expect("prancha gerada");
        assert_eq!(linha.nome, p.nome);
        assert_eq!(linha.folha, p.formato.rotulo(), "folha de {}", linha.nome);
        assert_eq!(
            linha.escala,
            escala_gravada(s.projeto(), *id),
            "escala de {}",
            linha.nome
        );
        let vistas = modelo::vistas_da_prancha(s.projeto().vista(), *id).len();
        assert_eq!(linha.vistas, vistas, "vistas de {}", linha.nome);
    }
}

/// `saem` e `editadas_que_ficam` batem com a geração: o móvel desmarcado sai com as pranchas dele, e a
/// prancha editada à mão de um móvel marcado fica. A prévia e a geração dão o mesmo `saem`.
#[test]
fn saem_e_editadas_que_ficam_batem_com_a_geracao() {
    let (mut s, ids) = sessao_com(&PontoDePartida::TODOS[..3]);
    let (m1, m2, m3) = (ids[0], ids[1], ids[2]);
    let plano = gerar_caderno_dos_moveis(
        s.projeto(),
        &opcoes(),
        &sel_todos(),
        &DadosDoCarimboDoCaderno::default(),
    );
    s.gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("gera tudo");

    // Uma prancha do primeiro móvel, editada à mão.
    let da_m1 = plano
        .moveis
        .iter()
        .find(|m| m.movel == m1)
        .expect("m1 no caderno");
    let nome_editada = &plano.plano.pranchas[da_m1.pranchas[0]].nome;
    let mut projeto = s.projeto().clone();
    let editada = id_da_prancha(&projeto, nome_editada);
    marcar_prancha_editada(&mut projeto, editada).expect("marca a prancha");
    let mut s = Sessao::com_projeto(projeto);

    // Desmarcar m2 e m3: as pranchas deles saem, a editada de m1 fica.
    let saem_esperado: usize = plano
        .moveis
        .iter()
        .filter(|m| m.movel == m2 || m.movel == m3)
        .map(|m| m.pranchas.len())
        .sum();
    let previa = s
        .previa_do_caderno_dos_moveis(&opcoes(), &sel(&[m1]))
        .expect("prévia");
    assert_eq!(previa.editadas_que_ficam, 1, "a editada de m1 fica");
    assert_eq!(previa.saem, saem_esperado, "saem só as pranchas de m2 e m3");
    assert_eq!(previa.retituladas, 0, "nenhum móvel mudou de número");

    // A mesma conta, pela geração de verdade: as pranchas do caderno que somem pelo `Id`.
    let antes: Vec<Id<Prancha>> = pranchas_dos_moveis(s.projeto())
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let gerado = s
        .gerar_caderno_dos_moveis(&opcoes(), &sel(&[m1]))
        .expect("gera só m1");
    let depois: Vec<Id<Prancha>> = pranchas_dos_moveis(s.projeto())
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let saem_real = antes.iter().filter(|id| !depois.contains(id)).count();
    assert_eq!(
        saem_real, previa.saem,
        "prévia e geração dão o mesmo `saem`"
    );
    assert!(depois.contains(&editada), "a editada continua no projeto");
    assert!(
        s.mensagem().starts_with(&format!(
            "Caderno dos móveis gerado: {} prancha(s), 1 preservada(s).",
            gerado.pranchas_criadas.len()
        )),
        "{}",
        s.mensagem()
    );
}

/// M5b, correções 4, item 5: a prévia conta as editadas que o caderno retitula. Dois móveis trocam de número, e as
/// duas pranchas editadas (uma de cada) levam o nome novo: `retituladas` é 2.
#[test]
fn previa_conta_as_editadas_retituladas_pela_troca_de_numero() {
    let (mut s, ids) = sessao_com(&PontoDePartida::TODOS[..2]);
    s.gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("gera tudo");
    let mut projeto = s.projeto().clone();
    let plano = gerar_caderno_dos_moveis(
        &projeto,
        &opcoes(),
        &sel_todos(),
        &DadosDoCarimboDoCaderno::default(),
    );
    for m in &plano.moveis {
        let nome = &plano.plano.pranchas[m.pranchas[0]].nome;
        let id = id_da_prancha(&projeto, nome);
        marcar_prancha_editada(&mut projeto, id).expect("marca a prancha");
    }
    let (a, b) = (ids[0], ids[1]);
    let na = projeto.obter(a).expect("móvel a").numero;
    let nb = projeto.obter(b).expect("móvel b").numero;
    projeto
        .transacao("trocar números", |tx| {
            tx.alterar(a, |m: &mut Movel| m.numero = nb)?;
            tx.alterar(b, |m: &mut Movel| m.numero = na)
        })
        .expect("trocar números");

    let s = Sessao::com_projeto(projeto);
    let previa = s
        .previa_do_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("prévia");
    assert_eq!(previa.editadas_que_ficam, 2, "{previa:?}");
    assert_eq!(previa.retituladas, 2, "{previa:?}");
}

/// Seleção vazia, móvel que não existe e projeto sem móvel: erro, e o projeto e o histórico não mudam.
#[test]
fn selecao_vazia_e_movel_inexistente_dao_erro_sem_mudar_nada() {
    const ERRO: &str = "Marque pelo menos um móvel.";
    let (mut s, _) = sessao_com(&PontoDePartida::TODOS[..2]);
    let json_antes = json(s.projeto());
    let historico_antes = (s.pode_desfazer(), s.pode_refazer());
    let vazia = SelecaoDeMoveis::Alguns(BTreeSet::new());
    let inexistente = SelecaoDeMoveis::Alguns(BTreeSet::from([Id::<Movel>::novo()]));
    for selecao in [&vazia, &inexistente] {
        assert_eq!(
            s.previa_do_caderno_dos_moveis(&opcoes(), selecao)
                .err()
                .as_deref(),
            Some(ERRO)
        );
        assert_eq!(
            s.gerar_caderno_dos_moveis(&opcoes(), selecao)
                .err()
                .as_deref(),
            Some(ERRO)
        );
    }
    assert_eq!(json(s.projeto()), json_antes, "o erro não muda o projeto");
    assert_eq!((s.pode_desfazer(), s.pode_refazer()), historico_antes);

    let mut vazio = Sessao::nova();
    assert_eq!(
        vazio
            .gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
            .err()
            .as_deref(),
        Some(ERRO),
        "projeto sem móvel"
    );
}

/// Um passo de desfazer volta ao projeto de antes, e o refazer põe o caderno de volta.
#[test]
fn desfazer_e_refazer_o_caderno_dos_moveis() {
    let (mut s, _) = sessao_com(&PontoDePartida::TODOS[..2]);
    let antes = json(s.projeto());
    s.gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("gera");
    let depois = json(s.projeto());
    assert_ne!(antes, depois, "o caderno mudou o projeto");
    assert_eq!(
        s.desfazer().as_deref(),
        Some("Gerar caderno dos móveis"),
        "o nome do passo vem de TipoDeCaderno::Marcenaria"
    );
    assert_eq!(json(s.projeto()), antes);
    assert_eq!(s.refazer().as_deref(), Some("Gerar caderno dos móveis"));
    assert_eq!(json(s.projeto()), depois);
}

/// Grava a sessão num `.axarq` de verdade (o pacote `arquivo`, no disco) e a reabre.
fn gravar_e_reabrir(s: &Sessao) -> Sessao {
    let pasta = std::env::temp_dir().join(format!(
        "axiordos-m5b-1c-{}-{}",
        std::process::id(),
        modelo::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&pasta).expect("pasta temporária");
    let caminho = pasta.join("obra.axarq");
    let mut doc = Documento::novo(s.projeto(), ConfigArquivo::padrao()).expect("doc novo");
    for (_, rec) in s.projeto().recursos().iter() {
        if let Some(arqs) = s.arquivos_dos_recursos().get(&rec.hash) {
            doc.adicionar_recurso(
                arqs.conteudo_no_arquivo().into_owned(),
                &rec.extensao,
                &rec.nome_original,
            )
            .expect("adicionar recurso");
        }
    }
    doc.definir_laudos(s.laudos().clone());
    doc.salvar_como(&caminho, s.projeto()).expect("salvar");
    doc.fechar().expect("fechar o documento que gravou");
    let aberto = match Documento::abrir(&caminho, ConfigArquivo::padrao()).expect("abrir") {
        Abertura::Aberto(a) => a,
        _ => panic!("esperava Abertura::Aberto"),
    };
    let (reaberta, _avisos) = Sessao::de_arquivo_com_laudos(
        aberto.projeto,
        aberto.documento.recursos(),
        aberto.documento.laudos(),
    );
    aberto
        .documento
        .fechar()
        .expect("fechar o documento aberto");
    let _ = std::fs::remove_dir_all(&pasta);
    reaberta
}

/// As pendências de "móvel mudou" do caderno dos móveis no projeto.
fn mudou(p: &Projeto) -> Vec<String> {
    cad2d::caderno::pendencias_do_caderno(p, TipoDeCaderno::Marcenaria)
        .into_iter()
        .filter(|x| x.tipo == TipoDePendencia::MovelMudou)
        .map(|x| x.descricao)
        .collect()
}

/// M5b, correções 1c, item 3: o caderno gerado, gravado no `.axarq` e reaberto, não acusa móvel mudou, com todos
/// os pontos de partida juntos. Idem depois de desfazer e refazer uma mudança que o caderno não desenha (a
/// posição) e uma que desenha (o nome), que volta a acusar só enquanto ela estiver feita.
#[test]
fn caderno_gravado_e_reaberto_nao_acusa_movel_mudou() {
    let (mut s, ids) = sessao_com(&PontoDePartida::TODOS);
    s.gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("gera");
    assert!(mudou(s.projeto()).is_empty(), "logo depois de gerar");
    let reaberta = gravar_e_reabrir(&s);
    assert!(
        mudou(reaberta.projeto()).is_empty(),
        "gravado e reaberto: {:?}",
        mudou(reaberta.projeto())
    );

    // A posição não entra na digital: desfazer e refazer não acusam nada.
    s.aplicar_no_projeto(|p| {
        p.transacao("mover o móvel", |tx| {
            tx.alterar(ids[0], |m: &mut Movel| {
                m.posicao = modelo::Transformacao::translacao(500.0, 0.0, 0.0)
            })
        })
    })
    .expect("mover");
    assert!(mudou(s.projeto()).is_empty(), "a posição não muda o móvel");
    s.desfazer().expect("desfazer a posição");
    assert!(mudou(s.projeto()).is_empty(), "depois de desfazer");
    s.refazer().expect("refazer a posição");
    assert!(mudou(s.projeto()).is_empty(), "depois de refazer");
    let reaberta = gravar_e_reabrir(&s);
    assert!(
        mudou(reaberta.projeto()).is_empty(),
        "gravado depois de refazer"
    );

    // O nome muda a digital: acusa; desfazer volta ao caderno gerado; refazer acusa de novo.
    s.aplicar_no_projeto(|p| {
        p.transacao("renomear o móvel", |tx| {
            tx.alterar(ids[0], |m: &mut Movel| m.nome = "Estante".to_owned())
        })
    })
    .expect("renomear");
    assert_eq!(mudou(s.projeto()).len(), 1, "o nome muda o móvel");
    s.desfazer().expect("desfazer o nome");
    assert!(mudou(s.projeto()).is_empty(), "desfeito o nome, nada muda");
    s.refazer().expect("refazer o nome");
    assert_eq!(mudou(s.projeto()).len(), 1, "refeito o nome, muda de novo");
    s.gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("regera");
    let reaberta = gravar_e_reabrir(&s);
    assert!(
        mudou(reaberta.projeto()).is_empty(),
        "regerado, gravado e reaberto"
    );
}

/// Regerar sem mudar nada mantém os `Id` das pranchas e das vistas.
#[test]
fn regerar_mantem_os_ids_das_pranchas_e_das_vistas() {
    let (mut s, _) = sessao_com(&PontoDePartida::TODOS[..3]);
    let primeira = s
        .gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("primeira geração");
    let pranchas_1: BTreeSet<Id<Prancha>> = pranchas_dos_moveis(s.projeto())
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let segunda = s
        .gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("regeração");
    let pranchas_2: BTreeSet<Id<Prancha>> = pranchas_dos_moveis(s.projeto())
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(pranchas_1, pranchas_2, "as pranchas mantêm os Id");
    let vistas_1: BTreeSet<_> = primeira.vistas_criadas.iter().copied().collect();
    let vistas_2: BTreeSet<_> = segunda.vistas_criadas.iter().copied().collect();
    assert_eq!(vistas_1, vistas_2, "as vistas mantêm os Id");
    assert!(
        vistas_2.iter().all(|v| s.projeto().obter(*v).is_some()),
        "cada vista ainda existe no projeto"
    );
}

/// Um nome com vírgula ("Torre, A") não confunde a conta das pendências: a pendência da vista que não
/// cabe conta só na prancha da torre, e o balcão fica sem pendência.
#[test]
fn nome_com_virgula_conta_as_pendencias_na_prancha_certa() {
    let mut s = Sessao::nova();
    let cat = catalogo(false);
    let mut torre = pedido(PontoDePartida::Torre, "MDF-B18");
    torre.nome = Some("Torre, A".into());
    s.inserir_movel_de_partida(&torre, &cat).expect("torre");
    let mut balcao = pedido(PontoDePartida::Balcao, "MDF-B18");
    balcao.nome = Some("Balcao".into());
    s.inserir_movel_de_partida(&balcao, &cat).expect("balcão");

    // A externa em 1:10 numa A3 não cabe na torre (2100 mm): pendência só dela.
    let mut op = opcoes();
    op.vistas.externa.escala = EscalaPedida::Fixa(10);
    op.vistas.externa.folha = FolhaPedida::Fixa(FormatoDaPrancha::A3_PAISAGEM);
    let previa = s
        .previa_do_caderno_dos_moveis(&op, &sel_todos())
        .expect("prévia");

    let da_torre: Vec<_> = previa
        .pranchas
        .iter()
        .filter(|l| l.nome.contains("Torre, A"))
        .collect();
    let do_balcao: Vec<_> = previa
        .pranchas
        .iter()
        .filter(|l| l.nome.contains("Balcao"))
        .collect();
    assert!(!da_torre.is_empty() && !do_balcao.is_empty());
    assert!(
        da_torre.iter().any(|l| l.pendencias >= 1 && l.nao_cabe),
        "a vista da torre que não cabe conta na prancha dela: {:?}",
        da_torre
    );
    assert!(
        do_balcao.iter().all(|l| l.pendencias == 0 && !l.nao_cabe),
        "o balcão não recebe pendência da torre: {:?}",
        do_balcao
    );
}

/// A mensagem mostra até 5 avisos e conta o resto: "E mais K avisos.".
#[test]
fn mensagem_mostra_cinco_avisos_e_conta_o_resto() {
    let (mut s, _) = sessao_com(&PontoDePartida::TODOS[..1]);
    let mut com_avisos = opcoes();
    com_avisos.avisos_de_carga = (1..=7).map(|i| format!("aviso {i}")).collect();
    let gerado = s
        .gerar_caderno_dos_moveis(&com_avisos, &sel_todos())
        .expect("gera");
    let total = gerado.avisos.len();
    assert!(total >= 7, "os 7 avisos de carga estão no resultado");
    let msg = s.mensagem().to_owned();
    assert!(
        msg.starts_with(&format!(
            "Caderno dos móveis gerado: {} prancha(s), 0 preservada(s).",
            gerado.pranchas_criadas.len()
        )),
        "{msg}"
    );
    assert_eq!(msg.matches(" Aviso: ").count(), 5, "{msg}");
    assert!(msg.contains(" Aviso: aviso 1"), "{msg}");
    assert!(msg.contains(" Aviso: aviso 5"), "{msg}");
    assert!(!msg.contains("aviso 6"), "{msg}");
    assert!(
        msg.ends_with(&format!(" E mais {} avisos.", total - 5)),
        "{msg}"
    );
}

/// Com mais de 200 avisos, a mensagem diz o total real: os que o plano deixou de fora (`avisos_omitidos`)
/// entram na conta, e não só os 200 da lista (revisão 1 da parte B, item 3).
#[test]
fn mensagem_com_mais_de_200_avisos_conta_o_total_real() {
    let (mut s, _) = sessao_com(&PontoDePartida::TODOS[..1]);
    let mut muitos = opcoes();
    muitos.avisos_de_carga = (1..=250).map(|i| format!("aviso {i}")).collect();
    let plano = gerar_caderno_dos_moveis(
        s.projeto(),
        &muitos,
        &sel_todos(),
        &DadosDoCarimboDoCaderno::default(),
    );
    let total = plano.plano.avisos.len() + plano.avisos_omitidos;
    assert!(total >= 250, "total {total}");
    assert!(plano.avisos_omitidos > 0, "sem avisos fora da lista");
    s.gerar_caderno_dos_moveis(&muitos, &sel_todos())
        .expect("gera");
    let msg = s.mensagem().to_owned();
    assert!(
        msg.ends_with(&format!(" E mais {} avisos.", total - 5)),
        "total {total}: {msg}"
    );
}

/// Um aviso a mais, no singular: "E mais 1 aviso.".
#[test]
fn mensagem_com_seis_avisos_diz_um_a_mais_no_singular() {
    let (mut s, _) = sessao_com(&PontoDePartida::TODOS[..1]);
    // Quantos avisos o plano já tem sem os de carga: os de carga completam 6 no total.
    let base = gerar_caderno_dos_moveis(
        s.projeto(),
        &opcoes(),
        &sel_todos(),
        &DadosDoCarimboDoCaderno::default(),
    );
    let ja_tem = base.plano.avisos.len() + base.avisos_omitidos;
    assert!(ja_tem < 6, "avisos do plano sem carga: {ja_tem}");
    let mut seis = opcoes();
    seis.avisos_de_carga = (1..=(6 - ja_tem)).map(|i| format!("aviso {i}")).collect();
    s.gerar_caderno_dos_moveis(&seis, &sel_todos())
        .expect("gera");
    let msg = s.mensagem().to_owned();
    assert!(msg.ends_with(" E mais 1 aviso."), "{msg}");
}

/// Com o caderno da arquitetura no projeto, as pranchas dele não entram em `saem` nem em
/// `editadas_que_ficam`, e a arquitetura não muda com a geração dos móveis.
#[test]
fn caderno_da_arquitetura_nao_conta_nos_numeros_dos_moveis() {
    let mut projeto = Projeto::novo("Casa teste");
    projeto
        .transacao("nível", |tx| {
            tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            Ok(())
        })
        .expect("nível");
    let mut s = Sessao::com_projeto(projeto);
    let cat = catalogo(false);
    let ids: Vec<Id<Movel>> = PontoDePartida::TODOS[..2]
        .iter()
        .map(|p| {
            s.inserir_movel_de_partida(&pedido(*p, "MDF-B18"), &cat)
                .expect("móvel")
        })
        .collect();
    s.gerar_caderno_arquitetura(&OpcoesDoCaderno::default())
        .expect("arquitetura");
    let arquitetura_antes: Vec<Id<Prancha>> = s
        .projeto()
        .pranchas()
        .iter()
        .filter(|(_, p)| caderno_da_prancha(&p.carimbo) == Some(TipoDeCaderno::Arquitetura))
        .map(|(id, _)| id)
        .collect();
    assert!(
        !arquitetura_antes.is_empty(),
        "o caderno da arquitetura gera pranchas"
    );

    s.gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("móveis");
    // Uma prancha da arquitetura editada à mão: a prévia dos móveis não a conta.
    let mut p = s.projeto().clone();
    marcar_prancha_editada(&mut p, arquitetura_antes[0]).expect("marca a da arquitetura");
    let s = Sessao::com_projeto(p);
    let plano = gerar_caderno_dos_moveis(
        s.projeto(),
        &opcoes(),
        &sel_todos(),
        &DadosDoCarimboDoCaderno::default(),
    );
    let m2 = plano
        .moveis
        .iter()
        .find(|m| m.movel == ids[1])
        .expect("m2")
        .pranchas
        .len();
    let previa = s
        .previa_do_caderno_dos_moveis(&opcoes(), &sel(&[ids[0]]))
        .expect("prévia");
    assert_eq!(
        previa.editadas_que_ficam, 0,
        "a editada da arquitetura não conta"
    );
    assert_eq!(previa.saem, m2, "só as pranchas de m2 saem");
    let arq_depois: Vec<Id<Prancha>> = s
        .projeto()
        .pranchas()
        .iter()
        .filter(|(_, p)| caderno_da_prancha(&p.carimbo) == Some(TipoDeCaderno::Arquitetura))
        .map(|(id, _)| id)
        .collect();
    assert_eq!(
        arq_depois, arquitetura_antes,
        "a arquitetura não muda com os móveis"
    );
}

/// Medição do caderno dos móveis (M5b, parte 2d): 20, 100 e 300 móveis do motor, misturando os pontos
/// de partida. Não roda no `cargo test` normal. Rode com
/// `cargo test --release -p editor --test caderno_moveis medicao -- --ignored --nocapture`.
/// O JSON é o `serde_json` do projeto (não é o `.axarq`, que vem empacotado).
#[test]
#[ignore = "medição: rode em --release com --ignored --nocapture"]
fn medicao_do_caderno_dos_moveis() {
    const MIB: f64 = 1024.0 * 1024.0;
    println!(
        "moveis\tpranchas\tvistas\tinserir_ms\tprevia_ms\tgerar_ms\tregerar_ms\tclonar_ms\tpreparar_ms\texecutar_ms\taplicar_pronto_ms\tpendencias_ms\tjson_antes_MiB\tjson_depois_MiB"
    );
    for n in [20usize, 100, 300] {
        let partidas: Vec<PontoDePartida> = (0..n)
            .map(|i| PontoDePartida::TODOS[i % PontoDePartida::TODOS.len()])
            .collect();
        let t = Instant::now();
        let (mut s, _) = sessao_com(&partidas);
        let inserir = t.elapsed();
        let antes = json(s.projeto()).len();

        let t = Instant::now();
        s.previa_do_caderno_dos_moveis(&opcoes(), &sel_todos())
            .expect("prévia");
        let previa = t.elapsed();

        let t = Instant::now();
        let res = s
            .gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
            .expect("gera");
        let gerar = t.elapsed();
        let depois = json(s.projeto()).len();

        let t = Instant::now();
        s.gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
            .expect("regera");
        let regerar = t.elapsed();

        // M6a: o preparo da prévia (a cópia do `Projeto`), a conta (`executar`, que pode ir a uma thread) e a
        // aplicação do pronto, em separado. Depois do caderno gerado: são regerações, como `regerar_ms`.
        let t = Instant::now();
        let copia = s.projeto().clone();
        let clonar = t.elapsed();
        drop(copia);

        let t = Instant::now();
        let trabalho = s.preparar_caderno_dos_moveis(&opcoes(), &sel_todos());
        let preparar = t.elapsed();

        let t = Instant::now();
        let pronto = trabalho.executar().expect("executar");
        let executar = t.elapsed();

        let t = Instant::now();
        s.aplicar_caderno_dos_moveis_pronto(&pronto)
            .expect("aplicar o pronto");
        let aplicar_pronto = t.elapsed();

        // Abrir as pendências do caderno dos móveis, sem nenhuma mudança (M5b, correções 1a: abaixo de 200 ms).
        let t = Instant::now();
        let pendencias =
            cad2d::caderno::pendencias_do_caderno(s.projeto(), TipoDeCaderno::Marcenaria);
        let pendencias_ms = t.elapsed();
        println!(
            "pendencias: {} em {} ms",
            pendencias.len(),
            pendencias_ms.as_millis()
        );

        println!(
            "{n}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.3}\t{:.3}",
            res.pranchas_criadas.len(),
            res.vistas_criadas.len(),
            inserir.as_millis(),
            previa.as_millis(),
            gerar.as_millis(),
            regerar.as_millis(),
            clonar.as_millis(),
            preparar.as_millis(),
            executar.as_millis(),
            aplicar_pronto.as_millis(),
            pendencias_ms.as_millis(),
            antes as f64 / MIB,
            depois as f64 / MIB,
        );
    }
}

/// Medição da ficha de cada peça (D8, M7b): 100 móveis do motor, com a ficha desligada e ligada, cada uma numa
/// sessão nova. Não roda no `cargo test` normal. Rode com
/// `cargo test --release -p editor --test caderno_moveis medicao_da_ficha -- --ignored --nocapture`.
#[test]
#[ignore = "medição: rode em --release com --ignored --nocapture"]
fn medicao_da_ficha_de_peca_com_cem_moveis() {
    let partidas: Vec<PontoDePartida> = (0..100usize)
        .map(|i| PontoDePartida::TODOS[i % PontoDePartida::TODOS.len()])
        .collect();
    println!("ficha\tpranchas\tvistas\tpreparar_executar_ms\tgerar_ms");
    for (nome, op) in [("desligada", opcoes()), ("ligada", opcoes_com_ficha())] {
        let (s, _) = sessao_com(&partidas);
        let t = Instant::now();
        let pronto = s
            .preparar_caderno_dos_moveis(&op, &sel_todos())
            .executar()
            .expect("executar");
        let preparar_executar = t.elapsed();
        let fichas = pronto
            .previa
            .conteudos
            .iter()
            .filter(|c| c.contains("ficha"))
            .count();

        let (mut s, _) = sessao_com(&partidas);
        let t = Instant::now();
        let res = s.gerar_caderno_dos_moveis(&op, &sel_todos()).expect("gera");
        let gerar = t.elapsed();
        println!(
            "{nome}\t{}\t{}\t{}\t{}\t(pranchas com ficha: {fichas})",
            res.pranchas_criadas.len(),
            res.vistas_criadas.len(),
            preparar_executar.as_millis(),
            gerar.as_millis(),
        );
    }
}

/// PDF de rascunho do caderno dos móveis, com 4 móveis e dados inventados, em
/// `caderno-dos-moveis.pdf`, na pasta temporária do sistema. Não roda no `cargo test` normal. Rode com
/// `cargo test -p editor --test caderno_moveis pdf_de_rascunho -- --ignored --nocapture`.
#[test]
#[ignore = "gera o PDF de rascunho na pasta temporária (rode com --ignored)"]
fn pdf_de_rascunho_do_caderno_de_quatro_moveis() {
    let partidas = [
        PontoDePartida::Balcao,
        PontoDePartida::Gaveteiro,
        PontoDePartida::Torre,
        PontoDePartida::BalcaoEmL,
    ];
    let (mut s, _) = sessao_com(&partidas);
    s.editar_dados_do_projeto(editor::DadosDoProjeto {
        nome: "Obra de exemplo (dados inventados)".into(),
        cliente: "Cliente Exemplo".into(),
        endereco: "Rua Inventada, 100".into(),
        responsavel: "Responsável Exemplo".into(),
    })
    .expect("dados da obra");
    let res = s
        .gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("gera o caderno");
    // Como o editor exporta: a borda das janelas é só da tela, não sai no PDF.
    let opcoes_da_prancha = OpcoesDaPrancha {
        bordas_das_janelas: false,
        ..OpcoesDaPrancha::default()
    };
    let saida = cad2d::caderno::exportar_pdf_do_caderno(
        s.projeto(),
        TipoDeCaderno::Marcenaria,
        &res.pranchas_criadas,
        &opcoes_da_prancha,
        &OpcoesDoPdf::default(),
        true,
    )
    .expect("PDF de rascunho");
    assert!(saida.bytes.starts_with(b"%PDF-"), "o arquivo é um PDF");
    let caminho = std::env::temp_dir().join("caderno-dos-moveis.pdf");
    std::fs::write(&caminho, &saida.bytes).expect("grava o PDF");
    println!(
        "PDF gravado em {}: {} pranchas, {} bytes",
        caminho.display(),
        res.pranchas_criadas.len(),
        saida.bytes.len()
    );
}

// ---- Janelas que mostram o desenho inteiro (M5b, parte 2e) ----

/// Título da janela de vista, na camada que a prancha desenha (`AX-TITULO-VISTA`).
const CAMADA_DO_TITULO: &str = "AX-TITULO-VISTA";
/// Altura da faixa de título embaixo da janela de vista, em mm de papel.
const FAIXA_DO_TITULO_MM: f64 = 12.0;
/// Tolerância, em mm de papel, nas contas de janela.
const TOL_MM: f64 = 0.1;

/// Caixa `[xmin, ymin, xmax, ymax]` de uma primitiva, na unidade dela. Arco: pontas e os quadrantes que
/// ele passa; círculo inteiro: a caixa do círculo; texto: os quatro cantos da caixa girada. Conta feita
/// aqui, sem `caixa_desenhada`, para o teste não depender do que testa.
fn caixa_da_primitiva(forma: &FormaPrimitiva) -> [f64; 4] {
    let mut c = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut ponto = |x: f64, y: f64| {
        c[0] = c[0].min(x);
        c[1] = c[1].min(y);
        c[2] = c[2].max(x);
        c[3] = c[3].max(y);
    };
    match forma {
        FormaPrimitiva::Segmento { a, b } => {
            ponto(a.x, a.y);
            ponto(b.x, b.y);
        }
        FormaPrimitiva::Poligono { pontos, .. } => {
            for q in pontos {
                ponto(q.x, q.y);
            }
        }
        FormaPrimitiva::Texto(t) => {
            for q in t.cantos() {
                ponto(q.x, q.y);
            }
        }
        FormaPrimitiva::Arco {
            centro,
            raio,
            angulo_inicio,
            angulo_fim,
            circulo,
        } => {
            if *circulo {
                ponto(centro.x - raio, centro.y - raio);
                ponto(centro.x + raio, centro.y + raio);
            } else {
                let mut varre = angulo_fim - angulo_inicio;
                if varre <= 0.0 {
                    varre += 360.0;
                }
                let mut angulos = vec![*angulo_inicio, angulo_inicio + varre];
                for k in 0..4 {
                    let ang = 90.0 * f64::from(k);
                    if (ang - angulo_inicio).rem_euclid(360.0) < varre {
                        angulos.push(ang);
                    }
                }
                for ang in angulos {
                    let (s, co) = ang.to_radians().sin_cos();
                    ponto(centro.x + raio * co, centro.y + raio * s);
                }
            }
        }
    }
    c
}

/// A união de duas caixas `[xmin, ymin, xmax, ymax]`.
fn unir(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// Uma janela de vista da prancha, com o que é preciso para pôr o modelo no papel:
/// `papel = centro + (modelo - centro_vista) / den` (a janela não gira nem desloca o alvo).
struct JanelaDaVista {
    vista: Id<DefinicaoDeVista>,
    cx: f64,
    cy: f64,
    largura: f64,
    altura: f64,
    cvx: f64,
    cvy: f64,
    den: f64,
}

impl JanelaDaVista {
    /// O retângulo da janela no papel, `[xmin, ymin, xmax, ymax]` (mm).
    fn borda(&self) -> [f64; 4] {
        [
            self.cx - self.largura / 2.0,
            self.cy - self.altura / 2.0,
            self.cx + self.largura / 2.0,
            self.cy + self.altura / 2.0,
        ]
    }

    /// Uma caixa do modelo, posta no papel (a transformação é linear e sem giro).
    fn caixa_no_papel(&self, c: [f64; 4]) -> [f64; 4] {
        [
            self.cx + (c[0] - self.cvx) / self.den,
            self.cy + (c[1] - self.cvy) / self.den,
            self.cx + (c[2] - self.cvx) / self.den,
            self.cy + (c[3] - self.cvy) / self.den,
        ]
    }
}

/// As janelas de vista de uma prancha (a de número 1 é o papel, e a que não tem vista não conta).
fn janelas_de_vista(p: &Projeto, id: Id<Prancha>) -> Vec<JanelaDaVista> {
    let mut saida = Vec::new();
    let Some((_, desenho)) = p.vista().desenho_da_prancha(id) else {
        return saida;
    };
    for folha in &desenho.documento.folhas {
        for e in &folha.entidades {
            let Forma2D::Janela(j) = &e.forma else {
                continue;
            };
            let (Some(vista), true) = (j.vista, j.numero != 1 && j.estado != 0) else {
                continue;
            };
            let den = f64::from(
                p.obter(vista)
                    .expect("vista da janela")
                    .escala
                    .denominador(),
            );
            saida.push(JanelaDaVista {
                vista,
                cx: j.centro.x,
                cy: j.centro.y,
                largura: j.largura,
                altura: j.altura,
                cvx: j.centro_vista.x,
                cvy: j.centro_vista.y,
                den,
            });
        }
    }
    saida
}

/// É janela de quadro (de peças ou de ferragens): não leva título e a janela é o próprio quadro.
fn e_quadro(p: &Projeto, vista: Id<DefinicaoDeVista>) -> bool {
    matches!(
        p.obter(vista).map(|d| &d.tipo),
        Some(TipoDaVista::DetalheDeMarcenaria {
            conteudo: ConteudoDaMarcenaria::QuadroDePecas { .. }
                | ConteudoDaMarcenaria::QuadroDeFerragens { .. },
            ..
        })
    )
}

/// Para todo ponto de partida, em toda janela de vista das pranchas do caderno dos móveis:
/// (a) toda primitiva da vista cai dentro da janela; (b) o título (12 mm de baixo da janela) não toca
/// primitiva nenhuma da vista, no desenho que a prancha monta; (c) quadro: sem título, e a janela é o
/// contorno dele (0,1 mm); vista de desenho: 2 mm de folga em cima, dos lados e 14 embaixo (o título
/// cabe nos 12 de baixo, mais 2 mm de respiro); (d) o carimbo diz a escala das vistas de desenho.
/// As falhas são juntadas e conferidas no fim, para o relatório mostrar todas de uma vez.
#[test]
fn janela_mostra_o_desenho_inteiro_e_o_titulo_fica_fora_dele() {
    let versao = VersaoDoModelo::nova(IdentidadeDoProjeto::de_numero(1), 1);
    let mut falhas: Vec<String> = Vec::new();
    // Quantas janelas de desenho e de quadro entraram na conta: sem elas, o teste passaria em vazio.
    let (mut de_desenho, mut de_quadro) = (0usize, 0usize);
    // As escalas e folhas que saem: a automática (a regra da escala), e três combinações fixas.
    let variantes = {
        let mut externa_a3 = opcoes();
        externa_a3.vistas.externa.escala = EscalaPedida::Fixa(10);
        externa_a3.vistas.externa.folha = FolhaPedida::Fixa(folha(SerieDePapel::A3));
        let mut interna_corte = opcoes();
        interna_corte.vistas.interna.escala = EscalaPedida::Fixa(20);
        interna_corte.vistas.corte.escala = EscalaPedida::Fixa(50);
        interna_corte.vistas.corte.folha = FolhaPedida::Fixa(folha(SerieDePapel::A2));
        let mut quadros = opcoes();
        quadros.vistas.quadro_de_pecas.folha = FolhaPedida::Fixa(folha(SerieDePapel::A3));
        quadros.vistas.quadro_de_ferragens.folha = FolhaPedida::Fixa(folha(SerieDePapel::A4));
        vec![opcoes(), externa_a3, interna_corte, quadros]
    };
    for partida in PontoDePartida::TODOS {
        for opc in &variantes {
            let (s, _) = montar(partida, "MDF-B18", false);
            let mut p = s.projeto().clone();
            let pl = gerar_caderno_dos_moveis(
                &p,
                opc,
                &SelecaoDeMoveis::Todos,
                &DadosDoCarimboDoCaderno::default(),
            );
            aplicar_caderno_dos_moveis(&mut p, &pl).expect("aplicar");
            // As pranchas em que uma vista não cabe ficam com pendência (o PDF não sai): essas não são as que
            // saem, e ficam fora da conta. O resto tem de cumprir (a) a (d).
            let nao_cabem: Vec<String> = pl
                .plano
                .pendencias
                .iter()
                .filter(|q| matches!(q.tipo, TipoDePendencia::VistaNaoCabe))
                .map(|q| q.prancha.clone())
                .collect();
            let pranchas: Vec<(Id<Prancha>, String)> = p
                .vista()
                .pranchas_em_ordem()
                .into_iter()
                .filter(|(_, pr)| {
                    caderno_da_prancha(&pr.carimbo) == Some(TipoDeCaderno::Marcenaria)
                })
                .map(|(id, pr)| (id, pr.nome.clone()))
                .filter(|(_, nome)| {
                    !nao_cabem
                        .iter()
                        .any(|t| format!(", {t}, ").contains(&format!(", {nome}, ")))
                })
                .collect();
            assert!(!pranchas.is_empty(), "{partida:?}: sem prancha do caderno");
            for (id, nome) in pranchas {
                let rotulo = format!("{partida:?} {nome}");
                let montada = montar_prancha(
                    &p,
                    id,
                    versao,
                    &mut CacheDeVistas::novo(),
                    &OpcoesDaPrancha::default(),
                )
                .expect("prancha montada");
                let janelas = janelas_de_vista(&p, id);
                for j in &janelas {
                    let quadro = e_quadro(&p, j.vista);
                    let vista = gerar_vista(
                        &p,
                        j.vista,
                        LimitesDaVista::default(),
                        &OpcoesExibicao::default(),
                    );
                    if vista.exibicao.primitivas.is_empty() {
                        falhas.push(format!("{rotulo}: vista vazia"));
                        continue;
                    }
                    let borda = j.borda();
                    if quadro {
                        de_quadro += 1;
                    } else {
                        de_desenho += 1;
                    }
                    // (a) cada primitiva da vista cai dentro da janela; o desenho todo sai no papel.
                    let mut desenho = [
                        f64::INFINITY,
                        f64::INFINITY,
                        f64::NEG_INFINITY,
                        f64::NEG_INFINITY,
                    ];
                    for prim in &vista.exibicao.primitivas {
                        let no_papel = j.caixa_no_papel(caixa_da_primitiva(&prim.forma));
                        if !(no_papel[0] >= borda[0] - TOL_MM
                            && no_papel[1] >= borda[1] - TOL_MM
                            && no_papel[2] <= borda[2] + TOL_MM
                            && no_papel[3] <= borda[3] + TOL_MM)
                        {
                            falhas.push(format!(
                            "{rotulo}: primitiva {:?} fora da janela {borda:?} (no papel {no_papel:?})",
                            prim.forma
                        ));
                        }
                        desenho = unir(desenho, no_papel);
                    }
                    if quadro {
                        // (c) sem título, e a janela é o contorno do quadro.
                        let dentro = |x: f64, y: f64| {
                            x >= borda[0] && x <= borda[2] && y >= borda[1] && y <= borda[3]
                        };
                        let titulo_no_quadro = montada.exibicao.primitivas.iter().any(|q| {
                        q.camada.as_ref() == CAMADA_DO_TITULO
                            && matches!(&q.forma, FormaPrimitiva::Texto(t) if dentro(t.base.x, t.base.y))
                    });
                        if titulo_no_quadro {
                            falhas.push(format!("{rotulo}: quadro com título"));
                        }
                        let lados = [
                            ("esquerda", desenho[0], borda[0]),
                            ("embaixo", desenho[1], borda[1]),
                            ("direita", desenho[2], borda[2]),
                            ("em cima", desenho[3], borda[3]),
                        ];
                        for (lado, do_desenho, da_janela) in lados {
                            if (do_desenho - da_janela).abs() > TOL_MM {
                                falhas.push(format!(
                                "{rotulo}: quadro com folga {lado} de {:.3} mm (janela não é o contorno)",
                                do_desenho - da_janela
                            ));
                            }
                        }
                    } else {
                        // (c) folga: 2 mm dos lados e em cima, 14 mm embaixo (o título fica nos 12 de baixo).
                        let folgas = [
                            ("esquerda", desenho[0] - borda[0], 2.0),
                            ("embaixo", desenho[1] - borda[1], 14.0),
                            ("direita", borda[2] - desenho[2], 2.0),
                            ("em cima", borda[3] - desenho[3], 2.0),
                        ];
                        for (lado, medida, esperada) in folgas {
                            if (medida - esperada).abs() > TOL_MM {
                                falhas.push(format!(
                                "{rotulo}: folga {lado} de {medida:.3} mm, esperada {esperada} mm"
                            ));
                            }
                        }
                        // (b) o título, na faixa de baixo da janela, não toca primitiva da vista.
                        let faixa = [borda[0], borda[1], borda[2], borda[1] + FAIXA_DO_TITULO_MM];
                        for q in &montada.exibicao.primitivas {
                            if q.camada.as_ref() == CAMADA_DO_TITULO {
                                continue;
                            }
                            let Some(rc) = &q.recorte else {
                                continue;
                            };
                            let desta_janela = (rc.min.x - borda[0]).abs() <= TOL_MM
                                && (rc.min.y - borda[1]).abs() <= TOL_MM
                                && (rc.max.x - borda[2]).abs() <= TOL_MM
                                && (rc.max.y - borda[3]).abs() <= TOL_MM;
                            if !desta_janela {
                                continue;
                            }
                            let c = caixa_da_primitiva(&q.forma);
                            let toca = c[0] < faixa[2]
                                && c[2] > faixa[0]
                                && c[1] < faixa[3]
                                && c[3] > faixa[1];
                            if toca {
                                falhas.push(format!(
                                    "{rotulo}: primitiva {:?} na faixa do título {faixa:?}",
                                    q.forma
                                ));
                            }
                        }
                    }
                }
                // (d) o carimbo diz a escala das vistas de desenho: uma só, ou "Indicadas"; sem nenhuma, vazio.
                let campos =
                    modelo::valores_automaticos(p.vista(), id, "2026-12-25").expect("carimbo");
                let escala = campos
                    .iter()
                    .find(|(c, _)| *c == modelo::CampoAutomatico::EscalaDasVistas)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default();
                let mut dens: Vec<u32> = janelas
                    .iter()
                    .filter(|j| !e_quadro(&p, j.vista))
                    .map(|j| j.den as u32)
                    .collect();
                dens.sort_unstable();
                dens.dedup();
                let esperada = match dens[..] {
                    [] => String::new(),
                    [d] => format!("1:{d}"),
                    _ => "Indicadas".to_owned(),
                };
                if escala != esperada {
                    falhas.push(format!(
                        "{rotulo}: escala do carimbo «{escala}», esperada «{esperada}»"
                    ));
                }
            }
        }
    }
    assert!(
        de_desenho > 0 && de_quadro > 0,
        "janelas conferidas: {de_desenho} de desenho, {de_quadro} de quadro"
    );
    let categorias = [
        "primitiva",
        "folga",
        "faixa do título",
        "quadro com título",
        "quadro com folga",
        "escala do carimbo",
        "vista vazia",
    ];
    let contagens: Vec<String> = categorias
        .iter()
        .map(|c| format!("{c}: {}", falhas.iter().filter(|f| f.contains(c)).count()))
        .collect();
    assert!(
        falhas.is_empty(),
        "{} falhas nas janelas ({}):\n{}",
        falhas.len(),
        contagens.join(", "),
        falhas
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// M5b, correções 2, item 4: a prévia diz quantos avisos ficaram de fora da lista (com 201 avisos, um fica de
/// fora), e a conta da lista mais os de fora é o total de verdade.
#[test]
fn previa_conta_os_avisos_que_ficaram_de_fora() {
    let (s, _) = sessao_com(&PontoDePartida::TODOS[..1]);
    let sem_carga = gerar_caderno_dos_moveis(
        s.projeto(),
        &opcoes(),
        &sel_todos(),
        &DadosDoCarimboDoCaderno::default(),
    );
    let mut muitos = opcoes();
    muitos.avisos_de_carga = (1..=201).map(|i| format!("aviso {i}")).collect();
    let previa = s
        .previa_do_caderno_dos_moveis(&muitos, &sel_todos())
        .expect("prévia");
    assert_eq!(previa.avisos.len(), 200);
    assert_eq!(previa.avisos_omitidos, 1 + sem_carga.plano.avisos.len());
    assert_eq!(
        previa.avisos.len() + previa.avisos_omitidos,
        201 + sem_carga.plano.avisos.len()
    );
}

// ------------------------------------------------- M6a: preparar, executar e aplicar o pronto

/// A mensagem de quem aplica um pronto depois de o projeto mudar (a mesma que a sessão escreve).
const ERRO_DA_VERSAO: &str =
    "O projeto mudou depois da prévia: espere a prévia nova e aplique de novo.";

/// Compilação: o trabalho e o pronto podem ir a uma thread (`Send + 'static`); o pronto é `Clone + Debug`.
#[test]
fn trabalho_e_pronto_podem_ir_a_uma_thread() {
    fn exige_send_e_static<T: Send + 'static>() {}
    fn exige_clone_debug_send<T: Clone + std::fmt::Debug + Send>() {}
    exige_send_e_static::<editor::TrabalhoDoCadernoDosMoveis>();
    exige_clone_debug_send::<editor::CadernoDosMoveisPronto>();
}

/// `executar` numa `std::thread` de verdade dá a mesma prévia que `previa_do_caderno_dos_moveis`, e não muda a sessão.
#[test]
fn executar_numa_thread_da_a_mesma_previa() {
    let (s, _) = sessao_com(&PontoDePartida::TODOS[..3]);
    let previa = s
        .previa_do_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("prévia");
    let json_antes = json(s.projeto());
    let trabalho = s.preparar_caderno_dos_moveis(&opcoes(), &sel_todos());
    let pronto = std::thread::spawn(move || trabalho.executar())
        .join()
        .expect("a thread não entrou em pânico")
        .expect("executar");
    assert_eq!(pronto.previa, previa, "a thread dá a prévia de hoje");
    assert_eq!(
        json(s.projeto()),
        json_antes,
        "preparar e executar não mudam a sessão"
    );
}

/// Projeto sem móvel e seleção vazia: "Marque pelo menos um móvel.", como a prévia de hoje.
#[test]
fn sem_movel_ou_selecao_vazia_dao_a_mensagem_de_hoje() {
    let vazio = Sessao::nova();
    let erro = vazio
        .preparar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .executar()
        .unwrap_err();
    assert_eq!(erro, "Marque pelo menos um móvel.");
    assert_eq!(
        vazio
            .previa_do_caderno_dos_moveis(&opcoes(), &sel_todos())
            .unwrap_err(),
        erro
    );

    let (s, ids) = sessao_com(&PontoDePartida::TODOS[..2]);
    let erro = s
        .preparar_caderno_dos_moveis(&opcoes(), &sel(&[]))
        .executar()
        .unwrap_err();
    assert_eq!(erro, "Marque pelo menos um móvel.");
    assert_eq!(ids.len(), 2);
}

/// Móvel apagado depois de marcado: a seleção o ignora, e o pronto só tem os que sobram.
#[test]
fn movel_apagado_depois_da_selecao_e_ignorado() {
    let (mut s, ids) = sessao_com(&PontoDePartida::TODOS[..3]);
    let selecao = sel(&ids);
    s.aplicar_no_projeto(|p| {
        p.transacao("apagar o móvel", |tx| tx.remover_movel_em_cascata(ids[0]))
    })
    .expect("apagar");
    let pronto = s
        .preparar_caderno_dos_moveis(&opcoes(), &selecao)
        .executar()
        .expect("executar com dois móveis");
    assert_eq!(pronto.previa.moveis.len(), 2);
    assert!(pronto.previa.moveis.iter().all(|m| m.movel != ids[0]));
}

/// Projeto mudado entre preparar e aplicar (um móvel renomeado): erro, e o projeto fica igual.
#[test]
fn projeto_mudou_entre_preparar_e_aplicar_da_erro_e_nada_muda() {
    let (mut s, ids) = sessao_com(&PontoDePartida::TODOS[..2]);
    let pronto = s
        .preparar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .executar()
        .expect("executar");
    s.aplicar_no_projeto(|p| {
        p.transacao("renomear o móvel", |tx| {
            tx.alterar(ids[0], |m: &mut Movel| m.nome = "Estante".to_owned())
        })
    })
    .expect("renomear");
    let antes = json(s.projeto());
    assert_eq!(
        s.aplicar_caderno_dos_moveis_pronto(&pronto).unwrap_err(),
        ERRO_DA_VERSAO
    );
    assert_eq!(json(s.projeto()), antes, "o erro não muda o projeto");
}

/// Desfazer e refazer entre o preparo e a aplicação mudam a versão: dá erro nos dois casos.
#[test]
fn desfazer_e_refazer_entre_os_dois_da_erro() {
    let (mut s, ids) = sessao_com(&PontoDePartida::TODOS[..2]);
    s.aplicar_no_projeto(|p| {
        p.transacao("renomear o móvel", |tx| {
            tx.alterar(ids[0], |m: &mut Movel| m.nome = "Estante".to_owned())
        })
    })
    .expect("renomear");
    let pronto = s
        .preparar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .executar()
        .expect("executar");
    s.desfazer().expect("desfazer");
    assert_eq!(
        s.aplicar_caderno_dos_moveis_pronto(&pronto).unwrap_err(),
        ERRO_DA_VERSAO
    );
    s.refazer().expect("refazer");
    assert_eq!(
        s.aplicar_caderno_dos_moveis_pronto(&pronto).unwrap_err(),
        ERRO_DA_VERSAO
    );
}

/// Somente leitura: preparar e executar funcionam; aplicar dá o erro de hoje (o de `gerar`).
#[test]
fn somente_leitura_prepara_executa_e_aplicar_da_o_erro_de_hoje() {
    let (mut s, _) = sessao_com(&PontoDePartida::TODOS[..2]);
    s.definir_somente_leitura(true);
    let pronto = s
        .preparar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .executar()
        .expect("executar em somente leitura");
    let erro = s.aplicar_caderno_dos_moveis_pronto(&pronto).unwrap_err();
    assert_eq!(erro, "projeto aberto em modo somente leitura");
    assert_eq!(
        erro,
        s.gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
            .unwrap_err()
    );
}

/// Aplicar o mesmo pronto duas vezes: a segunda dá o erro da versão.
#[test]
fn aplicar_o_mesmo_pronto_duas_vezes_da_erro_na_segunda() {
    let (mut s, _) = sessao_com(&PontoDePartida::TODOS[..2]);
    let pronto = s
        .preparar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .executar()
        .expect("executar");
    s.aplicar_caderno_dos_moveis_pronto(&pronto)
        .expect("primeira aplicação");
    assert_eq!(
        s.aplicar_caderno_dos_moveis_pronto(&pronto).unwrap_err(),
        ERRO_DA_VERSAO
    );
}

/// Duas sessões com o mesmo projeto e a mesma versão: o pronto de uma não se aplica na outra (M6b, item 8).
/// O erro é o da versão, e a sessão que recebeu o pronto fica igual.
#[test]
fn pronto_de_outra_sessao_na_mesma_versao_da_erro_e_nada_muda() {
    let partidas = &PontoDePartida::TODOS[..2];
    let (mut origem, _) = sessao_com(partidas);
    let (mut outra, _) = sessao_com(partidas);
    assert_eq!(
        origem.versao_do_projeto(),
        outra.versao_do_projeto(),
        "as duas sessões têm de estar na mesma versão para o teste provar a identidade"
    );
    let pronto = origem
        .preparar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .executar()
        .expect("executar");
    let antes = json(outra.projeto());
    assert_eq!(
        outra
            .aplicar_caderno_dos_moveis_pronto(&pronto)
            .unwrap_err(),
        ERRO_DA_VERSAO
    );
    assert_eq!(
        json(outra.projeto()),
        antes,
        "o erro não muda a outra sessão"
    );
    origem
        .aplicar_caderno_dos_moveis_pronto(&pronto)
        .expect("o pronto continua valendo na sessão de origem");
}

/// Desfazer uma vez depois de aplicar volta ao projeto de antes.
#[test]
fn desfazer_depois_de_aplicar_o_pronto_volta_tudo() {
    let (mut s, _) = sessao_com(&PontoDePartida::TODOS[..3]);
    let antes = json(s.projeto());
    let pronto = s
        .preparar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .executar()
        .expect("executar");
    s.aplicar_caderno_dos_moveis_pronto(&pronto)
        .expect("aplicar");
    assert_ne!(json(s.projeto()), antes, "o caderno muda o projeto");
    s.desfazer().expect("desfazer");
    assert_eq!(json(s.projeto()), antes);
}

/// Os números de prancha do caderno e os móveis saem iguais ao de `gerar`, com os mesmos nomes, vistas e carimbos.
/// Os `Id` são novos em cada sessão: o carimbo e as ligações de móvel trocam cada `Id` pela posição no caderno.
#[test]
fn pronto_aplicado_da_o_mesmo_caderno_que_gerar() {
    let partidas = &PontoDePartida::TODOS[..4];
    let (mut por_pronto, _) = sessao_com(partidas);
    let (mut por_geracao, _) = sessao_com(partidas);
    let pronto = por_pronto
        .preparar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .executar()
        .expect("executar");
    por_pronto
        .aplicar_caderno_dos_moveis_pronto(&pronto)
        .expect("aplicar");
    por_geracao
        .gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("gerar");
    let a = pranchas_sem_ids(&por_pronto);
    assert!(!a.is_empty());
    assert_eq!(a, pranchas_sem_ids(&por_geracao));
    assert_eq!(por_pronto.mensagem(), por_geracao.mensagem());
    assert_eq!(
        por_pronto.moveis_para_o_caderno().len(),
        por_geracao.moveis_para_o_caderno().len()
    );
}

/// As pranchas saem em ordem de número; os móveis do caderno batem com a previa (ids, números e ambiente).
#[test]
fn listas_da_tela_batem_com_a_previa() {
    let (mut s, _) = sessao_com(&PontoDePartida::TODOS[..4]);
    let pronto = s
        .preparar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .executar()
        .expect("executar");
    s.aplicar_caderno_dos_moveis_pronto(&pronto)
        .expect("aplicar");
    let numeros: Vec<u32> = s
        .pranchas_do_caderno_dos_moveis()
        .iter()
        .map(|id| s.projeto().obter(*id).expect("prancha").numero)
        .collect();
    assert_eq!(numeros.len(), pranchas_dos_moveis(s.projeto()).len());
    assert!(
        numeros.windows(2).all(|par| par[0] < par[1]),
        "ordem de número"
    );

    let lista = s.moveis_para_o_caderno();
    assert_eq!(lista.len(), pronto.previa.moveis.len());
    for (linha, do_plano) in lista.iter().zip(&pronto.previa.moveis) {
        assert_eq!(linha.movel, do_plano.movel);
        assert_eq!(linha.numero, do_plano.numero);
        assert_eq!(linha.nome, do_plano.nome);
        assert_eq!(linha.sem_pecas, do_plano.sem_pecas);
        assert!(linha.ambiente.is_some(), "móvel de partida tem ambiente");
        assert_eq!(linha.nome_do_ambiente, do_plano.ambiente);
    }
    assert_eq!(
        s.pendencias_do_caderno_dos_moveis().len(),
        cad2d::caderno::pendencias_do_caderno(s.projeto(), TipoDeCaderno::Marcenaria).len()
    );
}

/// Uma prancha do caderno sem os `Id`: nome, número, folha, vistas (nome e escala) e carimbo.
type PranchaSemIds = (
    String,
    u32,
    String,
    Vec<(String, String)>,
    BTreeMap<String, String>,
);

/// As pranchas e os móveis do caderno, sem os `Id`: nome, número, folha, vistas (nome e escala) e carimbo, com cada
/// `Id` de móvel trocado pela posição dele na lista do caderno (`M0`, `M1`...).
fn pranchas_sem_ids(s: &Sessao) -> Vec<PranchaSemIds> {
    let p = s.projeto();
    let posicao: Vec<(String, String)> = s
        .moveis_para_o_caderno()
        .iter()
        .enumerate()
        .map(|(i, m)| (m.movel.to_string(), format!("M{i}")))
        .collect();
    let troca = |texto: &str| {
        posicao.iter().fold(texto.to_owned(), |t, (id, nome)| {
            t.replace(id.as_str(), nome)
        })
    };
    s.pranchas_do_caderno_dos_moveis()
        .into_iter()
        .map(|id| {
            let pr = p.obter(id).expect("prancha");
            let vistas = modelo::vistas_da_prancha(p.vista(), id)
                .into_iter()
                .map(|(v, escala)| {
                    let nome = p.obter(v).map(|d| d.nome.clone()).unwrap_or_default();
                    (nome, format!("{escala:?}"))
                })
                .collect();
            // As digitais (`MOVEIS_DO_CADERNO`, `ASSINATURA_CADERNO_MOVEIS`) são resumos que levam os `Id` das
            // peças: duas sessões nunca dão o mesmo. Aqui só se confere que existem; o resto do carimbo é exato.
            let carimbo = pr
                .carimbo
                .campos
                .iter()
                .map(|(k, v)| {
                    let valor = if k == "ASSINATURA_CADERNO_MOVEIS" {
                        "resumo".to_owned()
                    } else if k.starts_with("MOVEIS_DO_CADERNO") {
                        troca(v)
                            .split(',')
                            .map(|item| match item.split_once(':') {
                                Some((m, _)) => format!("{m}:resumo"),
                                None => item.to_owned(),
                            })
                            .collect::<Vec<_>>()
                            .join(",")
                    } else {
                        troca(v)
                    };
                    (k.clone(), valor)
                })
                .collect();
            (
                pr.nome.clone(),
                pr.numero,
                pr.formato.rotulo(),
                vistas,
                carimbo,
            )
        })
        .collect()
}

/// O que cada prancha da prévia mostra: uma entrada por prancha, sem o rótulo do móvel (M6b, correções 1, item 8).
#[test]
fn conteudos_da_previa_dizem_o_que_ha_em_cada_folha() {
    let (s, _) = sessao_com(&PontoDePartida::TODOS[..2]);
    let previa = s
        .previa_do_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("prévia");
    assert_eq!(previa.conteudos.len(), previa.pranchas.len());
    assert!(
        previa.conteudos.iter().all(|c| !c.is_empty()),
        "{:?}",
        previa.conteudos
    );
    assert!(
        previa.conteudos.iter().all(|c| !c.contains(": ")),
        "sem o rótulo do móvel: {:?}",
        previa.conteudos
    );
    assert!(
        previa.conteudos.iter().any(|c| c.contains("interna")),
        "{:?}",
        previa.conteudos
    );
}

/// As pendências da prévia batem, por conteúdo, com as do caderno depois de aplicar (M6b, correções 1, item 11).
#[test]
fn pendencias_da_previa_batem_por_conteudo_com_as_do_caderno() {
    let mut s = Sessao::nova();
    let cat = catalogo(false);
    let mut torre = pedido(PontoDePartida::Torre, "MDF-B18");
    torre.nome = Some("Torre, A".into());
    s.inserir_movel_de_partida(&torre, &cat).expect("torre");
    let mut op = opcoes();
    op.vistas.externa.escala = EscalaPedida::Fixa(10);
    op.vistas.externa.folha = FolhaPedida::Fixa(FormatoDaPrancha::A3_PAISAGEM);
    let pronto = s
        .preparar_caderno_dos_moveis(&op, &sel_todos())
        .executar()
        .expect("executar");
    assert!(
        !pronto.previa.pendencias.is_empty(),
        "o projeto tem pendência"
    );
    s.aplicar_caderno_dos_moveis_pronto(&pronto)
        .expect("aplicar");
    let da_previa: Vec<String> = pronto
        .previa
        .pendencias
        .iter()
        .map(|p| p.descricao.clone())
        .collect();
    let do_caderno: Vec<String> = s
        .pendencias_do_caderno_dos_moveis()
        .iter()
        .map(|p| p.descricao.clone())
        .collect();
    assert_eq!(da_previa, do_caderno);
}

/// As pranchas do caderno dos móveis com uma editada à mão e o caderno de arquitetura no projeto: saem só as dos
/// móveis (a editada inclusive); a arquitetura fica de fora (M6b, correções 1, item 11).
#[test]
fn pranchas_do_caderno_dos_moveis_com_editada_e_arquitetura_no_projeto() {
    let (mut s, _) = sessao_com(&PontoDePartida::TODOS[..2]);
    s.gerar_caderno_arquitetura(&OpcoesDoCaderno::default())
        .expect("arquitetura");
    let arquitetura: Vec<Id<Prancha>> = s
        .projeto()
        .pranchas()
        .iter()
        .filter(|(_, p)| caderno_da_prancha(&p.carimbo) == Some(TipoDeCaderno::Arquitetura))
        .map(|(id, _)| id)
        .collect();
    assert!(
        !arquitetura.is_empty(),
        "o caderno da arquitetura gera pranchas"
    );
    s.gerar_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("móveis");
    let dos_moveis: Vec<Id<Prancha>> = pranchas_dos_moveis(s.projeto())
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert!(!dos_moveis.is_empty());
    let editada = dos_moveis[0];
    let mut p = s.projeto().clone();
    marcar_prancha_editada(&mut p, editada).expect("marca a prancha do móvel");
    // Uma prancha feita à mão, sem caderno: também fica de fora.
    let numero = p.vista().proximo_numero_de_prancha();
    p.transacao("prancha à mão", |tx| {
        tx.criar_prancha(Prancha::nova(
            "Croqui à mão",
            numero,
            FormatoDaPrancha::A3_PAISAGEM,
        ))
        .map(|_| ())
    })
    .expect("prancha à mão");
    let a_mao: Vec<Id<Prancha>> = p
        .pranchas()
        .iter()
        .filter(|(_, q)| q.nome == "Croqui à mão")
        .map(|(id, _)| id)
        .collect();
    assert_eq!(a_mao.len(), 1);
    let s = Sessao::com_projeto(p);

    let do_caderno = s.pranchas_do_caderno_dos_moveis();
    let esperado: BTreeSet<Id<Prancha>> = dos_moveis.iter().copied().collect();
    assert_eq!(
        do_caderno.iter().copied().collect::<BTreeSet<_>>(),
        esperado
    );
    assert!(do_caderno.contains(&editada), "a editada conta");
    assert!(
        arquitetura.iter().all(|a| !do_caderno.contains(a)),
        "a arquitetura não entra"
    );
    assert!(!do_caderno.contains(&a_mao[0]), "a prancha à mão não entra");
}

/// Uma sessão com um balcão cujas chapas de número em `numeros` ganham um furo: a ficha de peça pede furação.
fn sessao_com_furos(numeros: &[u32]) -> (Sessao, Id<Movel>) {
    let (s, ids) = sessao_com(&PontoDePartida::TODOS[..1]);
    let m = ids[0];
    let mut projeto = s.projeto().clone();
    let chapas: Vec<Id<Chapa>> = projeto
        .chapas_do_movel(m)
        .filter(|(_, c)| numeros.contains(&c.numero))
        .map(|(id, _)| id)
        .collect();
    projeto
        .transacao("furos da ficha", |tx| {
            for id in chapas {
                tx.alterar(id, |c: &mut Chapa| {
                    c.usinagens.push(Usinagem::Furo {
                        face: Face::Principal,
                        x: Medida::de_mm(50.0).expect("x"),
                        y: Medida::de_mm(50.0).expect("y"),
                        diametro: Medida::de_mm(5.0).expect("diâmetro"),
                        profundidade: Medida::de_mm(11.0).expect("profundidade"),
                        passante: false,
                        escareado: false,
                        origem: OrigemUsinagem::Manual,
                    })
                })?;
            }
            Ok(())
        })
        .expect("furos");
    (Sessao::com_projeto(projeto), m)
}

/// As opções com a ficha de peça ligada.
fn opcoes_com_ficha() -> OpcoesDoCadernoDosMoveis {
    OpcoesDoCadernoDosMoveis {
        incluir_ficha_de_peca: true,
        ..opcoes()
    }
}

#[test]
fn previa_mostra_as_fichas_da_prancha_e_so_com_a_ficha_ligada() {
    // Sem a ficha ligada, nenhum item de ficha na prévia.
    let (s, _) = sessao_com_furos(&[2]);
    let sem = s
        .previa_do_caderno_dos_moveis(&opcoes(), &sel_todos())
        .expect("prévia");
    assert!(
        sem.conteudos.iter().all(|c| !c.contains("ficha")),
        "{:?}",
        sem.conteudos
    );

    // Com a ficha ligada, as fichas de cada prancha saem num item só: as peças 1 e 2 juntas, 3 e 4 juntas, a 5
    // sozinha e as 9 e 10 juntas (o balcão de partida já tem furação em todas as chapas, então cada uma tem
    // ficha; a 6, a 7 e a 8 ficam numa prancha sem ficha).
    let (s, _) = sessao_com_furos(&[2]);
    let com = s
        .previa_do_caderno_dos_moveis(&opcoes_com_ficha(), &sel_todos())
        .expect("prévia");
    assert!(
        com.conteudos.iter().any(|c| c == "fichas das peças 1 e 2"),
        "{:?}",
        com.conteudos
    );
    assert!(
        com.conteudos.iter().any(|c| c == "ficha da peça 5"),
        "{:?}",
        com.conteudos
    );
    assert!(
        com.conteudos.iter().any(|c| c == "fichas das peças 9 e 10"),
        "{:?}",
        com.conteudos
    );
}

#[test]
fn gerar_com_ficha_entra_no_desfazer() {
    let (mut s, _) = sessao_com_furos(&[2]);
    let antes = s.projeto().pranchas().len();
    s.gerar_caderno_dos_moveis(&opcoes_com_ficha(), &sel_todos())
        .expect("gera com a ficha");
    assert!(s.projeto().pranchas().len() > antes);
    assert!(s.desfazer().is_some(), "a geração entra no desfazer");
    assert_eq!(s.projeto().pranchas().len(), antes);
}
