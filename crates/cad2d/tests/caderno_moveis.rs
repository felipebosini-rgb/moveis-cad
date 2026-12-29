//! Caderno dos móveis (D8, M5b, parte 2a): o plano com a folha e a escala automáticas, as pranchas de
//! cada móvel, o arranjo, o carimbo, as pendências e a regeneração. Chapas feitas à mão (dados
//! inventados), com a mesma conta do motor de medição que o caderno usa.

#[allow(dead_code)]
#[path = "comum/casa_d7.rs"]
mod casa_d7;
mod comum_vistas;

use std::collections::{BTreeMap, BTreeSet};

use cad2d::caderno::ErroExportacaoCaderno;
use cad2d::caderno::{
    ConfigDaVista, DadosDoCarimboDoCaderno, EscalaPedida, FaixaDeEscala, FolhaPedida,
    OpcoesDoCaderno, OpcoesDoCadernoDosMoveis, Pendencia, PlanoDoCadernoDosMoveis, SelecaoDeMoveis,
    TipoDeCaderno, TipoDePendencia, aplicar, aplicar_caderno_dos_moveis, caderno_da_prancha,
    caminho_das_opcoes_dos_moveis, carregar_opcoes_dos_moveis, exportar_pdf_do_caderno, gerar,
    gerar_caderno_dos_moveis, marcar_prancha_editada, pendencias_do_caderno,
    pranchas_editadas_do_caderno, salvar_opcoes_dos_moveis,
};
use cad2d::cotas::largura_do_texto;
use cad2d::prancha::{OpcoesDaPrancha, PacoteDoCarimbo};
use cad2d::saida::pdf::OpcoesDoPdf;
use cad2d::vistas::{
    EtiquetasDeComodo, LimitesDaVista, ParametrosVista, camadas, gerar_detalhe_de_marcenaria,
};
use comum_vistas::{ambiente, chapa, inserir, material, mm, movel, mover_movel, remover_movel};
use modelo::{
    Ajuste, Alvo, Ambiente, BancadaVisual, Base, Bloco, Caixa, CampoAutomatico, Canto, Chapa,
    Chave, Conteudo, ConteudoDaMarcenaria, DefinicaoDeVista, Entidade2D, EscalaDaVista, Face,
    FerragemAplicada, Forma2D, FormatoDaPrancha, Historico, Id, IdQualquer, ItemFerragem, Lado,
    Linha, MargensDaPrancha, Material, Medida, Movel, Mudanca, Orientacao, Origem, OrigemUsinagem,
    PadraoConstrutivo, Papel, Passa, Prancha, Projeto, Propriedades, Receita, RegraFuracao,
    SerieDePapel, Tampo, TipoDeCanto, TipoMaterial, Transformacao, Usinagem, Vao, Vetor3D,
    valores_automaticos,
};

/// Um móvel de teste: o ambiente (nome e código), o nome, o número e as dimensões (largura,
/// profundidade, altura) em mm.
#[derive(Clone, Copy)]
struct Spec {
    amb: &'static str,
    codigo: u32,
    nome: &'static str,
    numero: u32,
    dims: (f64, f64, f64),
}

const BALCAO: (f64, f64, f64) = (800.0, 578.0, 820.0);
const TORRE: (f64, f64, f64) = (600.0, 560.0, 2100.0);
const ALTO: (f64, f64, f64) = (1200.0, 578.0, 2400.0);

fn folha(serie: SerieDePapel) -> FormatoDaPrancha {
    FormatoDaPrancha::Normalizado {
        serie,
        orientacao: Orientacao::Paisagem,
    }
}

fn a3() -> FormatoDaPrancha {
    folha(SerieDePapel::A3)
}

fn ajustar_codigo(p: &mut Projeto, amb: Id<Ambiente>, codigo: u32) {
    p.transacao("código do ambiente", |tx| {
        tx.alterar_meta(|meta| {
            meta.proximo_codigo_ambiente = meta.proximo_codigo_ambiente.max(codigo + 1)
        });
        tx.alterar(amb, |a: &mut Ambiente| a.codigo = codigo)
    })
    .expect("código do ambiente");
}

/// Põe o número do móvel, avançando o contador do projeto (ele não aceita número acima dele).
fn ajustar_numero(p: &mut Projeto, m: Id<Movel>, numero: u32) {
    p.transacao("número do móvel", |tx| {
        tx.alterar_meta(|meta| {
            meta.proximo_numero_movel = meta.proximo_numero_movel.max(numero + 1)
        });
        tx.alterar(m, |mv: &mut Movel| mv.numero = numero)
    })
    .expect("número do móvel");
}

/// Cópia do projeto com o campo `campo` tirado do primeiro objeto do JSON que `quem` aceita, como num
/// arquivo antigo (campo ausente vale 0). A transação sempre dá código a ambiente e número a peça novos
/// ou zerados, então o caso "sem código" e "sem número" só existe por esse caminho.
fn sem_campo_no_json(
    p: &Projeto,
    campo: &str,
    quem: &dyn Fn(&serde_json::Map<String, serde_json::Value>) -> bool,
) -> Projeto {
    fn tirar(
        v: &mut serde_json::Value,
        campo: &str,
        quem: &dyn Fn(&serde_json::Map<String, serde_json::Value>) -> bool,
    ) -> bool {
        match v {
            serde_json::Value::Object(mapa) => {
                if quem(mapa) {
                    mapa.remove(campo);
                    return true;
                }
                mapa.values_mut().any(|x| tirar(x, campo, quem))
            }
            serde_json::Value::Array(itens) => itens.iter_mut().any(|x| tirar(x, campo, quem)),
            _ => false,
        }
    }
    let mut v = serde_json::to_value(p).expect("json do projeto");
    assert!(tirar(&mut v, campo, quem), "{campo} no JSON");
    serde_json::from_value(v).expect("projeto com arquivo antigo")
}

fn numerar_chapas(p: &mut Projeto, m: Id<Movel>) {
    let ids: Vec<Id<Chapa>> = p.chapas_do_movel(m).map(|(id, _)| id).collect();
    p.transacao("numerar chapas", |tx| {
        for (k, id) in ids.iter().enumerate() {
            tx.alterar(*id, |c: &mut Chapa| c.numero = k as u32 + 1)?;
        }
        Ok(())
    })
    .expect("numerar chapas");
}

/// Monta o projeto com os móveis `specs` (na ordem dada). Cada ambiente tem o código do primeiro
/// móvel dele; as chapas de cada móvel saem numeradas.
fn montar(specs: &[Spec]) -> (Projeto, Vec<Id<Movel>>) {
    let mut p = Projeto::novo("teste");
    let mut ambientes: BTreeMap<&str, Id<Ambiente>> = BTreeMap::new();
    let mut ids = Vec::new();
    for s in specs {
        let amb = match ambientes.get(s.amb) {
            Some(a) => *a,
            None => {
                let a = ambiente(&mut p, s.amb, None);
                ajustar_codigo(&mut p, a, s.codigo);
                ambientes.insert(s.amb, a);
                a
            }
        };
        let m = movel(
            &mut p,
            amb,
            s.nome,
            Transformacao::translacao(0.0, 0.0, 0.0),
            s.dims,
        );
        ajustar_numero(&mut p, m, s.numero);
        numerar_chapas(&mut p, m);
        ids.push(m);
    }
    (p, ids)
}

fn tirar_chapas(p: &mut Projeto, m: Id<Movel>) {
    let ids: Vec<Id<Chapa>> = p.chapas_do_movel(m).map(|(id, _)| id).collect();
    p.transacao("tirar chapas", |tx| {
        for id in ids {
            tx.remover(id)?;
        }
        Ok(())
    })
    .expect("tirar chapas");
}

const BALCAO_A01: Spec = Spec {
    amb: "Cozinha",
    codigo: 1,
    nome: "Armário",
    numero: 1,
    dims: BALCAO,
};

fn plano(
    p: &Projeto,
    opcoes: &OpcoesDoCadernoDosMoveis,
    sel: &SelecaoDeMoveis,
) -> PlanoDoCadernoDosMoveis {
    gerar_caderno_dos_moveis(p, opcoes, sel, &DadosDoCarimboDoCaderno::default())
}

fn todos() -> SelecaoDeMoveis {
    SelecaoDeMoveis::Todos
}

/// Os nomes das vistas do plano, na ordem.
fn nomes_das_vistas(pl: &PlanoDoCadernoDosMoveis) -> Vec<String> {
    pl.plano
        .vistas
        .iter()
        .map(|v| v.definicao.nome.clone())
        .collect()
}

/// A escala (denominador) de cada vista do plano, na ordem.
fn escalas(pl: &PlanoDoCadernoDosMoveis) -> Vec<u32> {
    pl.plano
        .vistas
        .iter()
        .map(|v| v.definicao.escala.denominador())
        .collect()
}

/// As vistas de automática do balcão (externa, interna e corte do trecho 0), na escala `den`.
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

/// Se a caixa da janela cabe, sozinha, numa folha, na escala `den`: a conta da prancha, sem folga,
/// escrita aqui de novo (conferência independente). Carimbo padrão de 52 mm; a área útil tira 5 mm da
/// borda, a janela já leva o título dentro dela (sem faixa extra embaixo), e o fundo fica 5 mm acima
/// do topo do carimbo.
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

/// O esperado para o móvel (só vistas de escala automática): a menor folha em que alguma escala da
/// faixa 1:10 a 1:25 serve a todas, com a maior escala que serve nela; senão a maior folha com as
/// escalas depois do piso. `(folha, denominador, veio_de_fallback)`.
fn esperado(p: &Projeto, m: Id<Movel>) -> (FormatoDaPrancha, u32, bool) {
    let folhas = [a3(), folha(SerieDePapel::A2), folha(SerieDePapel::A1)];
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

/// Caso 1: Um balcão 800 x 820 x 578 numerado A-01: índice em A3 e as pranchas do móvel; todas as vistas
/// esperadas, na ordem; nenhuma escala fora de 10, 20, 25; as três de escala automática na mesma.
#[test]
fn balcao_numerado_sai_com_indice_em_a3_e_as_vistas_na_ordem() {
    let (p, _) = montar(&[BALCAO_A01]);
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    let pranchas = &pl.plano.pranchas;
    assert_eq!(pranchas[0].nome, "Índice dos móveis");
    assert_eq!(pranchas[0].formato, a3());
    assert!(pranchas[0].vistas_indices.is_empty());
    assert_eq!(
        nomes_das_vistas(&pl),
        vec![
            "A-01 Armário: externa",
            "A-01 Armário: interna",
            "A-01 Armário: corte",
            "A-01 Armário: peças",
        ]
    );
    let e = escalas(&pl);
    assert!(e[..3].iter().all(|d| [10, 20, 25].contains(d)), "{e:?}");
    assert!(e[..3].windows(2).all(|w| w[0] == w[1]), "{e:?}");
    assert_eq!(e[3], 1, "o quadro de peças é 1:1");
    assert_eq!(pl.moveis.len(), 1);
    assert!(!pl.moveis[0].sem_pecas);
    assert!(!pl.moveis[0].pranchas.is_empty());
}

/// Caso 2: Regra 20, por força bruta: a folha escolhida é a menor em que serve alguma escala da faixa, e a
/// escala é a maior que serve nela. Três formas de móvel, inclusive uma alta.
#[test]
fn a_folha_e_a_escala_automaticas_seguem_a_regra_por_forca_bruta() {
    for dims in [BALCAO, TORRE, ALTO] {
        let spec = Spec { dims, ..BALCAO_A01 };
        let (p, ids) = montar(&[spec]);
        let (folha_esp, den_esp, fallback) = esperado(&p, ids[0]);
        let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
        let da_mesa: Vec<u32> = pl
            .plano
            .vistas
            .iter()
            .take(3)
            .map(|v| v.definicao.escala.denominador())
            .collect();
        assert!(
            da_mesa.iter().all(|d| *d == den_esp),
            "dims {dims:?}: {da_mesa:?} != {den_esp}"
        );
        for pr in pl.plano.pranchas.iter().skip(1) {
            if pr.vistas_indices.iter().any(|&i| i < 3) {
                assert_eq!(pr.formato, folha_esp, "dims {dims:?}");
            }
        }
        assert_eq!(
            pl.plano
                .avisos
                .iter()
                .any(|a| a.contains("a escala desceu")),
            fallback,
            "dims {dims:?}: {:?}",
            pl.plano.avisos
        );
    }
}

/// Caso 3: Nenhuma janela sobreposta, fora da área útil ou sobre o carimbo; a escala gravada depois de
/// aplicar é a do plano.
#[test]
fn as_janelas_ficam_na_area_util_sem_se_sobrepor_e_a_escala_e_a_do_plano() {
    let specs = [
        BALCAO_A01,
        Spec {
            amb: "Cozinha",
            codigo: 1,
            nome: "Torre",
            numero: 2,
            dims: TORRE,
        },
    ];
    let (mut p, _) = montar(&specs);
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    let res = aplicar_caderno_dos_moveis(&mut p, &pl).expect("aplicar").0;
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
        for &(cx, cy, w, h) in &janelas {
            // A folga de 0,01 mm que `janelas_em_linhas` põe em cada janela (0,005 mm de cada lado).
            let tol = 0.01;
            assert!(
                cx - w / 2.0 >= x0 - tol && cx + w / 2.0 <= x1 + tol,
                "x fora da área útil em {}",
                pr.nome
            );
            assert!(
                cy - h / 2.0 >= fundo - tol && cy + h / 2.0 <= topo + tol,
                "y fora da área útil ou sobre o carimbo em {}",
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
}

/// Caso 4: Interna e corte do mesmo trecho na mesma prancha quando cabem juntos numa vazia. Nunca dois
/// móveis numa prancha.
#[test]
fn interna_e_corte_do_trecho_ficam_juntos_e_nunca_dois_moveis_numa_prancha() {
    let (p, _) = montar(&[
        BALCAO_A01,
        Spec {
            amb: "Cozinha",
            codigo: 1,
            nome: "Estante",
            numero: 2,
            dims: BALCAO,
        },
    ]);
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    for pr in pl.plano.pranchas.iter().skip(1) {
        let moveis: std::collections::BTreeSet<String> = pr
            .vistas_indices
            .iter()
            .map(|&i| {
                pl.plano.vistas[i]
                    .definicao
                    .nome
                    .split(':')
                    .next()
                    .unwrap_or("")
                    .to_owned()
            })
            .collect();
        assert!(moveis.len() <= 1, "dois móveis em {}: {moveis:?}", pr.nome);
    }
    let pr_interna = pl
        .plano
        .pranchas
        .iter()
        .find(|pr| {
            pr.vistas_indices
                .iter()
                .any(|&i| pl.plano.vistas[i].definicao.nome.ends_with(": interna"))
        })
        .expect("prancha da interna");
    assert!(
        pr_interna
            .vistas_indices
            .iter()
            .any(|&i| pl.plano.vistas[i].definicao.nome.ends_with(": corte"))
    );
}

/// Caso 5: Ordem com ambientes B e A, móveis sem número e nomes repetidos (" #2"). Seleção `Alguns`,
/// `Id` inexistente, projeto vazio, móvel sem chapas.
#[test]
fn ordem_rotulos_repetidos_selecao_e_casos_vazios() {
    let specs = [
        Spec {
            amb: "Cozinha",
            codigo: 2,
            nome: "Balcão",
            numero: 3,
            dims: BALCAO,
        },
        Spec {
            amb: "Sala",
            codigo: 1,
            nome: "Estante",
            numero: 2,
            dims: BALCAO,
        },
        Spec {
            amb: "Sala",
            codigo: 1,
            nome: "Armário",
            numero: 1,
            dims: BALCAO,
        },
        Spec {
            amb: "Sala",
            codigo: 1,
            nome: "Armário",
            numero: 0,
            dims: BALCAO,
        },
        Spec {
            amb: "Cozinha",
            codigo: 2,
            nome: "Armário",
            numero: 0,
            dims: BALCAO,
        },
    ];
    let (p, ids) = montar(&specs);
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    let mut sem_numero = [ids[3], ids[4]];
    sem_numero.sort();
    let esperada = [ids[2], ids[1], ids[0], sem_numero[0], sem_numero[1]];
    let ordem: Vec<Id<Movel>> = pl.moveis.iter().map(|m| m.movel).collect();
    assert_eq!(ordem, esperada.to_vec());
    assert_eq!(pl.moveis[0].numero, "A-01");
    assert_eq!(pl.moveis[2].numero, "B-03");
    assert_eq!(pl.moveis[3].numero, "A DEFINIR");
    let nomes = nomes_das_vistas(&pl);
    assert!(
        nomes.contains(&"A DEFINIR Armário #2: externa".to_owned()),
        "{nomes:?}"
    );

    // Seleção: só dois móveis, um Id que não existe é ignorado.
    let mut alguns = std::collections::BTreeSet::new();
    alguns.insert(ids[0]);
    alguns.insert(ids[2]);
    alguns.insert(Id::novo());
    let sel = plano(
        &p,
        &OpcoesDoCadernoDosMoveis::default(),
        &SelecaoDeMoveis::Alguns(alguns),
    );
    assert_eq!(
        sel.moveis.iter().map(|m| m.movel).collect::<Vec<_>>(),
        vec![ids[2], ids[0]]
    );

    // Projeto vazio: nem índice.
    let vazio = Projeto::novo("vazio");
    let pv = plano(&vazio, &OpcoesDoCadernoDosMoveis::default(), &todos());
    assert!(pv.plano.pranchas.is_empty());

    // Móvel sem chapas: só o índice, sem vista, com pendência de peças.
    let (mut sem, ids_sem) = montar(&[BALCAO_A01]);
    tirar_chapas(&mut sem, ids_sem[0]);
    let ps = plano(&sem, &OpcoesDoCadernoDosMoveis::default(), &todos());
    assert_eq!(ps.plano.pranchas.len(), 1);
    assert!(ps.moveis[0].sem_pecas);
    assert!(ps.plano.pendencias.iter().any(|x| x.campo == "peças"));
}

/// Caso 6: Escala fixa por tipo (corte 1:5) e folha fixa por tipo (quadro de peças em A2). Escala fixa que não
/// cabe: "não cabe" fixa, pendência, PDF final recusado e rascunho aceito.
#[test]
fn escala_e_folha_fixas_por_tipo_e_o_nao_cabe_fixo_trava_o_pdf_final() {
    let (p, _) = montar(&[BALCAO_A01]);
    let mut op = OpcoesDoCadernoDosMoveis::default();
    op.vistas.corte = ConfigDaVista {
        escala: EscalaPedida::Fixa(5),
        folha: FolhaPedida::Automatica,
    };
    op.vistas.quadro_de_pecas = ConfigDaVista {
        escala: EscalaPedida::Automatica,
        folha: FolhaPedida::Fixa(folha(SerieDePapel::A2)),
    };
    let pl = plano(&p, &op, &todos());
    let corte = pl
        .plano
        .vistas
        .iter()
        .find(|v| v.definicao.nome.ends_with(": corte"))
        .expect("corte");
    assert_eq!(corte.definicao.escala.denominador(), 5);
    let pr_pecas = pl
        .plano
        .pranchas
        .iter()
        .find(|pr| {
            pr.vistas_indices
                .iter()
                .any(|&i| pl.plano.vistas[i].definicao.nome.ends_with(": peças"))
        })
        .expect("prancha das peças");
    assert_eq!(pr_pecas.formato, folha(SerieDePapel::A2));

    // Escala 1:1 para o corte, de 820 mm de altura: não cabe em folha nenhuma, com a escala fixa.
    let mut apertado = OpcoesDoCadernoDosMoveis::default();
    apertado.vistas.corte = ConfigDaVista {
        escala: EscalaPedida::Fixa(1),
        folha: FolhaPedida::Automatica,
    };
    let pa = plano(&p, &apertado, &todos());
    let pr_corte = pa
        .plano
        .pranchas
        .iter()
        .find(|pr| {
            pr.carimbo
                .campos
                .contains_key(TipoDeCaderno::Marcenaria.campo_nao_cabe())
        })
        .expect("prancha do não cabe");
    assert!(
        pr_corte
            .carimbo
            .campos
            .contains_key(TipoDeCaderno::Marcenaria.campo_nao_cabe_fixa())
    );
    assert!(
        pa.plano
            .pendencias
            .iter()
            .any(|x| x.tipo == TipoDePendencia::VistaNaoCabe)
    );

    let mut projeto = p.clone();
    let res = aplicar_caderno_dos_moveis(&mut projeto, &pa)
        .expect("aplicar")
        .0;
    let ids: Vec<_> = res.pranchas_criadas.clone();
    let recusado = exportar_pdf_do_caderno(
        &projeto,
        TipoDeCaderno::Marcenaria,
        &ids,
        &OpcoesDaPrancha::default(),
        &OpcoesDoPdf::default(),
        false,
    );
    assert!(matches!(
        recusado,
        Err(ErroExportacaoCaderno::PendenciasEmAberto(_))
    ));
    let rascunho = exportar_pdf_do_caderno(
        &projeto,
        TipoDeCaderno::Marcenaria,
        &ids,
        &OpcoesDaPrancha::default(),
        &OpcoesDoPdf::default(),
        true,
    );
    assert!(rascunho.is_ok());
}

/// Caso 7: Regerar sem mudança: mesmos Ids de pranchas e de vistas. Prancha editada fica; móvel desmarcado:
/// as não editadas dele saem.
#[test]
fn regerar_sem_mudanca_mantem_os_ids_e_o_movel_desmarcado_sai() {
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            amb: "Cozinha",
            codigo: 1,
            nome: "Estante",
            numero: 2,
            dims: BALCAO,
        },
    ]);
    let op = OpcoesDoCadernoDosMoveis::default();
    let pl = plano(&p, &op, &todos());
    let r1 = aplicar_caderno_dos_moveis(&mut p, &pl)
        .expect("aplicar 1")
        .0;
    let pl2 = plano(&p, &op, &todos());
    let r2 = aplicar_caderno_dos_moveis(&mut p, &pl2)
        .expect("aplicar 2")
        .0;
    assert_eq!(r1.pranchas_criadas, r2.pranchas_criadas);
    assert_eq!(r1.vistas_criadas, r2.vistas_criadas);

    // Uma prancha do primeiro móvel é editada pela pessoa; depois, só o segundo fica marcado.
    // Pranchas do primeiro móvel: as do plano depois do índice (que fica sempre).
    let n0 = pl.moveis[0].pranchas.len();
    let do_primeiro: Vec<Id<Prancha>> = r1.pranchas_criadas[1..1 + n0].to_vec();
    let editada = do_primeiro[0];
    marcar_prancha_editada(&mut p, editada).expect("marcar");
    let so_o_segundo = {
        let mut s = std::collections::BTreeSet::new();
        s.insert(ids[1]);
        SelecaoDeMoveis::Alguns(s)
    };
    let pl3 = plano(&p, &op, &so_o_segundo);
    aplicar_caderno_dos_moveis(&mut p, &pl3).expect("aplicar 3");
    assert!(p.obter(editada).is_some(), "a editada fica");
    for id in do_primeiro.iter().filter(|id| **id != editada) {
        assert!(
            p.obter(*id).is_none(),
            "a não editada do móvel desmarcado saiu"
        );
    }
}

/// Caso 8: Cada pendência do caderno dos móveis, uma a uma, no plano e no projeto; resolvida, some.
#[test]
fn cada_pendencia_aparece_e_some_quando_resolvida() {
    // Ambiente sem código.
    let (p0, ids) = montar(&[Spec {
        amb: "Sala",
        codigo: 1,
        nome: "Armário",
        numero: 1,
        dims: BALCAO,
    }]);
    let mut p = sem_campo_no_json(&p0, "codigo", &|m| {
        m.get("nome") == Some(&serde_json::json!("Sala")) && m.contains_key("pe_direito")
    });
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    assert!(pl.plano.pendencias.iter().any(|x| x.campo == "codigo"));
    aplicar_caderno_dos_moveis(&mut p, &pl).expect("aplicar");
    assert!(
        pendencias_do_caderno(&p, TipoDeCaderno::Marcenaria)
            .iter()
            .any(|x| x.campo == "codigo")
    );
    let amb = p.moveis().obter(ids[0]).expect("móvel").ambiente;
    ajustar_codigo(&mut p, amb, 1);
    let pl2 = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    aplicar_caderno_dos_moveis(&mut p, &pl2).expect("aplicar 2");
    assert!(
        !pendencias_do_caderno(&p, TipoDeCaderno::Marcenaria)
            .iter()
            .any(|x| x.campo == "codigo")
    );

    // Móvel sem número.
    let (mut p, ids) = montar(&[BALCAO_A01]);
    p.transacao("sem número", |tx| {
        tx.alterar(ids[0], |m: &mut Movel| m.numero = 0)
    })
    .expect("sem número");
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    assert!(pl.plano.pendencias.iter().any(|x| x.campo == "numero"));
    // Peça sem número.
    let (p0, ids) = montar(&[BALCAO_A01]);
    let dono = serde_json::to_value(ids[0]).expect("id do móvel");
    let p = sem_campo_no_json(&p0, "numero", &|m| {
        m.get("movel") == Some(&dono) && m.contains_key("comprimento")
    });
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    assert!(
        pl.plano
            .pendencias
            .iter()
            .any(|x| x.campo == "numero das peças")
    );
    // Móvel sem chapas: pendência no índice, que é a prancha que a exportação lê.
    let (mut p, ids) = montar(&[BALCAO_A01]);
    tirar_chapas(&mut p, ids[0]);
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    aplicar_caderno_dos_moveis(&mut p, &pl).expect("aplicar sem peça");
    assert!(
        pendencias_do_caderno(&p, TipoDeCaderno::Marcenaria)
            .iter()
            .any(|x| x.campo == "peças")
    );
    let m = material(&mut p);
    let nova = chapa(
        ids[0],
        m,
        Papel::Divisoria,
        300.0,
        500.0,
        Transformacao::translacao(0.0, 0.0, 0.0),
    );
    inserir(&mut p, nova);
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    aplicar_caderno_dos_moveis(&mut p, &pl).expect("aplicar com peça");
    assert!(
        !pendencias_do_caderno(&p, TipoDeCaderno::Marcenaria)
            .iter()
            .any(|x| x.campo == "peças")
    );
}

/// Caso 9: `FOLHA`: com 3 pranchas de arquitetura e 5 de móveis, "M-01 de 5" a "M-05 de 5" (aqui: a
/// pranchas do grupo dos móveis, com o índice; a conta é a do grupo).
#[test]
fn folha_conta_so_o_grupo_dos_moveis() {
    let (mut p, _) = montar(&[BALCAO_A01]);
    p.transacao("pranchas da arquitetura", |tx| {
        for n in 1..=3u32 {
            tx.criar_prancha(Prancha::nova(format!("Arq {n}"), n, a3()))?;
        }
        Ok(())
    })
    .expect("pranchas");
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    let res = aplicar_caderno_dos_moveis(&mut p, &pl).expect("aplicar").0;
    let total = res.pranchas_criadas.len();
    for (k, id) in res.pranchas_criadas.iter().enumerate() {
        let valores = valores_automaticos(p.vista(), *id, "25/12/2026").expect("valores");
        let folha = valores
            .iter()
            .find(|(c, _)| matches!(c, modelo::CampoAutomatico::Folha))
            .map(|(_, v)| v.clone())
            .expect("folha");
        assert_eq!(folha, format!("M-{:02} de {total}", k + 1));
    }
}

/// Caso 10: Carimbo: padrão de 52 mm sem empresa. Com um bloco de empresa de 90 mm, o quadro de 28 linhas
/// cabe em A3 (o quadro não leva mais a faixa de título embaixo, M5b 2e); com um bloco de 120 mm, não
/// cabe e vai para A2.
#[test]
fn carimbo_de_90_mm_deixa_o_quadro_de_28_linhas_em_a3_e_carimbo_alto_manda_para_a2() {
    let mut p = Projeto::novo("quadro");
    let amb = ambiente(&mut p, "Cozinha", None);
    ajustar_codigo(&mut p, amb, 1);
    let m = movel(
        &mut p,
        amb,
        "Armário",
        Transformacao::translacao(0.0, 0.0, 0.0),
        BALCAO,
    );
    ajustar_numero(&mut p, m, 1);
    let mat = material(&mut p);
    for n in 6..=28u32 {
        let mut c = chapa(
            m,
            mat,
            Papel::Divisoria,
            300.0,
            500.0,
            Transformacao::translacao(0.0, 0.0, 0.0),
        );
        c.numero = n;
        c.nome = Some(format!("Peça {n}"));
        inserir(&mut p, c);
    }
    numerar_chapas(&mut p, m);
    let quadro_em = |pl: &PlanoDoCadernoDosMoveis| {
        pl.plano
            .pranchas
            .iter()
            .find(|pr| {
                pr.vistas_indices
                    .iter()
                    .any(|&i| pl.plano.vistas[i].definicao.nome.ends_with(": peças"))
            })
            .map(|pr| pr.formato)
            .expect("prancha do quadro")
    };
    let sem_empresa = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    assert_eq!(quadro_em(&sem_empresa), a3());

    let com_carimbo = |altura: f64| {
        let mut pacote = PacoteDoCarimbo {
            bloco: Bloco::novo("CARIMBO DA EMPRESA"),
            dependencias: Vec::new(),
            camadas: Vec::new(),
            tipos_linha: Vec::new(),
            estilos_texto: Vec::new(),
        };
        pacote.bloco.entidades.push(Entidade2D {
            id: Id::novo(),
            comuns: Propriedades::default(),
            forma: Forma2D::Linha(Linha {
                inicio: Vetor3D::novo(0.0, 0.0, 0.0),
                fim: Vetor3D::novo(0.0, altura, 0.0),
            }),
        });
        let dados = DadosDoCarimboDoCaderno {
            carimbo_da_empresa: Some(pacote),
            ..DadosDoCarimboDoCaderno::default()
        };
        gerar_caderno_dos_moveis(&p, &OpcoesDoCadernoDosMoveis::default(), &todos(), &dados)
    };
    // Com 90 mm (o bloco de antes) o quadro cabe em A3; com 120 mm, não cabe, e vai para A2.
    assert_eq!(quadro_em(&com_carimbo(90.0)), a3());
    assert_eq!(quadro_em(&com_carimbo(120.0)), folha(SerieDePapel::A2));
}

/// Caso 11: Opções: ida e volta em JSON; cada campo inválido volta ao padrão com aviso.
#[test]
fn opcoes_vao_e_voltam_e_campo_invalido_volta_ao_padrao() {
    let mut o = OpcoesDoCadernoDosMoveis {
        incluir_corte: false,
        fase: "Anteprojeto".to_owned(),
        faixa: FaixaDeEscala { teto: 10, piso: 50 },
        ..Default::default()
    };
    o.vistas.corte.escala = EscalaPedida::Fixa(5);
    let texto = serde_json::to_string(&o).expect("serializar");
    let volta: OpcoesDoCadernoDosMoveis = serde_json::from_str(&texto).expect("ler");
    assert_eq!(volta, o);

    let dir = std::env::temp_dir().join(format!("axiordos-caderno-moveis-{}", std::process::id()));
    let caminho = caminho_das_opcoes_dos_moveis(&dir);
    assert!(caminho.ends_with(std::path::Path::new("AxiordosArq").join("caderno-moveis.json")));
    salvar_opcoes_dos_moveis(&caminho, &o).expect("salvar");
    let lidas = carregar_opcoes_dos_moveis(&caminho).expect("carregar");
    assert!(!lidas.incluir_corte);
    assert!(lidas.avisos_de_carga.is_empty());

    std::fs::write(
        &caminho,
        r#"{"incluir_corte": "sim", "faixa": {"teto": 0, "piso": 25}, "fase": "", "vistas": {"corte": {"escala": 3}}, "folhas": "A3"}"#,
    )
    .expect("escrever");
    let ruim = carregar_opcoes_dos_moveis(&caminho).expect("carregar ruim");
    assert!(ruim.incluir_corte);
    assert_eq!(ruim.faixa, FaixaDeEscala { teto: 10, piso: 25 });
    assert_eq!(ruim.fase, "Projeto Executivo");
    assert_eq!(ruim.vistas.corte, ConfigDaVista::default());
    assert_eq!(ruim.folhas, OpcoesDoCadernoDosMoveis::default().folhas);
    assert_eq!(ruim.avisos_de_carga.len(), 5, "{:?}", ruim.avisos_de_carga);

    std::fs::write(&caminho, "{ quebrado").expect("escrever");
    assert!(carregar_opcoes_dos_moveis(&caminho).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------
// Índice dos móveis (D8, M5b, parte 2c)
// ---------------------------------------------------------------------------------------

/// O carimbo padrão (mm), o mesmo que as contas de `cabe_pela_regra` usam.
const CARIMBO_PADRAO_MM: f64 = 52.0;

/// Põe os móveis `specs` num projeto que já existe (como `montar`, mas sem criar o projeto).
fn inserir_moveis(p: &mut Projeto, specs: &[Spec]) -> Vec<Id<Movel>> {
    let mut ambientes: BTreeMap<&str, Id<Ambiente>> = BTreeMap::new();
    let mut ids = Vec::new();
    for s in specs {
        let amb = match ambientes.get(s.amb) {
            Some(a) => *a,
            None => {
                let a = ambiente(p, s.amb, None);
                ajustar_codigo(p, a, s.codigo);
                ambientes.insert(s.amb, a);
                a
            }
        };
        let m = movel(
            p,
            amb,
            s.nome,
            Transformacao::translacao(0.0, 0.0, 0.0),
            s.dims,
        );
        ajustar_numero(p, m, s.numero);
        numerar_chapas(p, m);
        ids.push(m);
    }
    ids
}

/// Os mesmos móveis num projeto da casa de teste, que já tem os códigos de ambiente 1 a 6: o código vai para 90.
fn na_casa(specs: &[Spec]) -> Vec<Spec> {
    specs.iter().map(|s| Spec { codigo: 90, ..*s }).collect()
}

/// Acrescenta `n` divisórias de 300 x 500 mm (dentro da caixa do móvel) e renumera as chapas do móvel.
fn acrescentar_pecas(p: &mut Projeto, m: Id<Movel>, n: u32) {
    let mat = material(p);
    for _ in 0..n {
        inserir(
            p,
            chapa(
                m,
                mat,
                Papel::Divisoria,
                300.0,
                500.0,
                Transformacao::translacao(0.0, 0.0, 0.0),
            ),
        );
    }
    numerar_chapas(p, m);
}

/// Sessenta balcões de 800 mm, A-01 a A-60, no mesmo ambiente (o caderno não olha a posição).
fn sessenta_moveis() -> Projeto {
    let mut p = Projeto::novo("sessenta");
    let amb = ambiente(&mut p, "Cozinha", None);
    ajustar_codigo(&mut p, amb, 1);
    for k in 1..=60u32 {
        let m = movel(
            &mut p,
            amb,
            &format!("Armário {k:02}"),
            Transformacao::translacao(0.0, 0.0, 0.0),
            BALCAO,
        );
        ajustar_numero(&mut p, m, k);
        numerar_chapas(&mut p, m);
    }
    p
}

/// Os textos do quadro (camada `AX-QUADRO`) da prancha `id`, na ordem em que o quadro os desenha.
fn textos_do_quadro(p: &Projeto, id: Id<Prancha>) -> Vec<String> {
    let (_, desenho) = p
        .vista()
        .desenho_da_prancha(id)
        .expect("a prancha do índice tem desenho");
    desenho.documento.folhas[0]
        .entidades
        .iter()
        .filter(|e| e.comuns.camada == camadas::QUADRO)
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

/// Os textos do quadro do índice da prancha `id`, por linha (cinco células por móvel). Confere o título (que
/// começa por "ÍNDICE DOS MÓVEIS") e o cabeçalho, que o quadro desenha primeiro, e devolve só as linhas.
fn linhas_do_indice(p: &Projeto, id: Id<Prancha>) -> Vec<Vec<String>> {
    let textos = textos_do_quadro(p, id);
    assert!(textos.len() >= 6, "título e cabeçalho: {textos:?}");
    assert!(textos[0].starts_with("ÍNDICE DOS MÓVEIS"), "{}", textos[0]);
    let cabecalho: Vec<&str> = textos[1..6].iter().map(String::as_str).collect();
    assert_eq!(
        cabecalho,
        ["Nº", "Móvel", "Ambiente", "L x A x P (mm)", "Folhas"]
    );
    textos[6..].chunks(5).map(<[String]>::to_vec).collect()
}

/// Uma linha do índice a partir das cinco células.
fn linha(celulas: [&str; 5]) -> Vec<String> {
    celulas.iter().map(|c| (*c).to_owned()).collect()
}

/// O texto da coluna "Folhas" de `n` pranchas seguidas, a partir de `inicio`: "-", "M-02" ou "M-02 a M-04".
fn faixa_de_folhas(inicio: usize, n: usize) -> String {
    match n {
        0 => "-".to_owned(),
        1 => format!("M-{inicio:02}"),
        _ => format!("M-{inicio:02} a M-{:02}", inicio + n - 1),
    }
}

/// Os M-NN que um texto de "Folhas" diz, um a um ("M-02 a M-04" sai em três; "sem peças" e "-" não dizem nenhum).
fn folhas_do_texto(texto: &str) -> Vec<String> {
    if texto == "-" || texto == "sem peças" {
        return Vec::new();
    }
    texto
        .split(", ")
        .flat_map(|pedaco| match pedaco.split_once(" a ") {
            Some((a, b)) => {
                let inicio: usize = a.trim_start_matches("M-").parse().expect("M-NN");
                let fim: usize = b.trim_start_matches("M-").parse().expect("M-NN");
                (inicio..=fim)
                    .map(|n| format!("M-{n:02}"))
                    .collect::<Vec<_>>()
            }
            None => vec![pedaco.to_owned()],
        })
        .collect()
}

/// O M-NN da FOLHA da prancha aplicada, sem o " de N" (o que o índice tem de mostrar).
fn m_do_carimbo(p: &Projeto, id: Id<Prancha>) -> String {
    let valores = valores_automaticos(p.vista(), id, "2026-12-25").expect("a prancha existe");
    let (_, folha) = valores
        .iter()
        .find(|(campo, _)| matches!(campo, CampoAutomatico::Folha))
        .expect("o campo FOLHA");
    folha.split(" de ").next().expect("M-NN").to_owned()
}

/// Confere, linha a linha do índice, que as folhas de cada móvel são as FOLHAS das pranchas dele, aplicadas.
fn conferir_folhas_do_indice(p: &Projeto, pl: &PlanoDoCadernoDosMoveis, criadas: &[Id<Prancha>]) {
    let indice: Vec<Vec<String>> = (0..pl.pranchas_de_indice)
        .flat_map(|k| linhas_do_indice(p, criadas[k]))
        .collect();
    assert_eq!(indice.len(), pl.moveis.len(), "uma linha por móvel");
    for (linha, movel) in indice.iter().zip(&pl.moveis) {
        let do_carimbo: Vec<String> = movel
            .pranchas
            .iter()
            .map(|&k| m_do_carimbo(p, criadas[k]))
            .collect();
        assert_eq!(
            folhas_do_texto(&linha[4]),
            do_carimbo,
            "móvel {}",
            movel.numero
        );
    }
}

/// Caso 1: três móveis, um sem peças e um de 65 peças (três pranchas ou mais de quadro de peças). Cada célula
/// confere com o móvel, e as folhas são as posições M-n que o plano dá a cada um (a M-01 é o índice).
#[test]
fn indice_tem_o_texto_de_cada_celula_dos_tres_moveis() {
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            amb: "Cozinha",
            codigo: 1,
            nome: "Sem peças",
            numero: 2,
            dims: BALCAO,
        },
        Spec {
            amb: "Cozinha",
            codigo: 1,
            nome: "Alto",
            numero: 3,
            dims: ALTO,
        },
    ]);
    tirar_chapas(&mut p, ids[1]);
    acrescentar_pecas(&mut p, ids[2], 65);
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    assert!(
        pl.moveis[2].pranchas.len() >= 3,
        "{:?}",
        pl.moveis[2].pranchas
    );
    let mut aplicado = p.clone();
    let criadas = aplicar_caderno_dos_moveis(&mut aplicado, &pl)
        .expect("aplicar")
        .0
        .pranchas_criadas;
    let linhas = linhas_do_indice(&aplicado, criadas[0]);
    let n1 = pl.moveis[0].pranchas.len();
    let n3 = pl.moveis[2].pranchas.len();
    let f1 = faixa_de_folhas(2, n1);
    let f3 = faixa_de_folhas(2 + n1, n3);
    assert_eq!(linhas.len(), 3);
    // A caixa do móvel inclui a porta da frente, que sai 18 mm além do corpo (578 + 18 = 596), como na externa.
    assert_eq!(
        linhas[0],
        linha(["A-01", "Armário", "Cozinha", "800 x 820 x 596", &f1])
    );
    assert_eq!(
        linhas[1],
        linha(["A-02", "Sem peças", "Cozinha", "-", "sem peças"])
    );
    assert_eq!(
        linhas[2],
        linha(["A-03", "Alto", "Cozinha", "1200 x 2400 x 596", &f3])
    );
}

/// Caso 2: o M-NN de cada prancha do móvel, no índice, é o da FOLHA dela aplicada. Três casos: projeto
/// limpo; uma prancha editada à mão no meio do móvel, com o caderno regerado (a editada fica com o número
/// dela, e as novas pulam esse número); e um caderno de arquitetura já no projeto (as pranchas dele não
/// contam no M-NN dos móveis).
#[test]
fn folhas_do_indice_sao_as_do_carimbo_em_tres_casos() {
    let specs = [
        BALCAO_A01,
        Spec {
            amb: "Cozinha",
            codigo: 1,
            nome: "Alto",
            numero: 2,
            dims: ALTO,
        },
        Spec {
            amb: "Cozinha",
            codigo: 1,
            nome: "Estante",
            numero: 3,
            dims: BALCAO,
        },
    ];
    let op = OpcoesDoCadernoDosMoveis::default();

    // 1: projeto limpo.
    let (mut p, ids) = montar(&specs);
    acrescentar_pecas(&mut p, ids[1], 65);
    let pl = plano(&p, &op, &todos());
    let criadas = aplicar_caderno_dos_moveis(&mut p, &pl)
        .expect("aplicar limpo")
        .0
        .pranchas_criadas;
    conferir_folhas_do_indice(&p, &pl, &criadas);

    // 2: a segunda prancha do Alto é editada à mão; o caderno é regerado.
    let editada = criadas[pl.moveis[1].pranchas[1]];
    marcar_prancha_editada(&mut p, editada).expect("marcar a editada");
    let pl2 = plano(&p, &op, &todos());
    let criadas2 = aplicar_caderno_dos_moveis(&mut p, &pl2)
        .expect("regerar com editada")
        .0
        .pranchas_criadas;
    assert!(p.obter(editada).is_some(), "a editada fica no projeto");
    conferir_folhas_do_indice(&p, &pl2, &criadas2);

    // 3: o caderno de arquitetura já está no projeto (casa de teste); os móveis entram depois dele.
    let mut casa = casa_d7::montar_casa_d7_completa();
    let p3 = &mut casa.projeto;
    let ids3 = inserir_moveis(p3, &na_casa(&specs));
    acrescentar_pecas(p3, ids3[1], 65);
    gerar_caderno(p3, TipoDeCaderno::Arquitetura);
    let pl3 = plano(p3, &op, &todos());
    let criadas3 = aplicar_caderno_dos_moveis(p3, &pl3)
        .expect("aplicar com a arquitetura")
        .0
        .pranchas_criadas;
    conferir_folhas_do_indice(p3, &pl3, &criadas3);
}

/// Caso 3: 60 móveis em A3 (34 linhas por prancha): duas pranchas de índice, com os nomes certos, as 60 linhas
/// na ordem, e nenhuma entidade do índice fora da área útil nem abaixo do topo do carimbo mais 5 mm.
#[test]
fn sessenta_moveis_em_a3_dao_duas_pranchas_de_indice_na_ordem_e_dentro_da_area_util() {
    let mut p = sessenta_moveis();
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    assert_eq!(pl.pranchas_de_indice, 2);
    let criadas = aplicar_caderno_dos_moveis(&mut p, &pl)
        .expect("aplicar")
        .0
        .pranchas_criadas;
    let nomes: Vec<String> = criadas[..2]
        .iter()
        .map(|id| p.obter(*id).expect("prancha").nome.clone())
        .collect();
    assert_eq!(nomes, ["Índice dos móveis", "Índice dos móveis (2)"]);
    assert_eq!(textos_do_quadro(&p, criadas[0])[0], "ÍNDICE DOS MÓVEIS");
    assert_eq!(textos_do_quadro(&p, criadas[1])[0], "ÍNDICE DOS MÓVEIS (2)");
    assert_eq!(linhas_do_indice(&p, criadas[0]).len(), 34);
    let linhas: Vec<Vec<String>> = criadas[..2]
        .iter()
        .flat_map(|id| linhas_do_indice(&p, *id))
        .collect();
    let numeros: Vec<String> = linhas.iter().map(|l| l[0].clone()).collect();
    let esperados: Vec<String> = (1..=60).map(|k| format!("A-{k:02}")).collect();
    assert_eq!(numeros, esperados);

    const EPS: f64 = 1e-6;
    for id in &criadas[..2] {
        let prancha = p.obter(*id).expect("prancha");
        let (larg, alt) = prancha.formato.dimensoes();
        let m = MargensDaPrancha::nbr_10068(&prancha.formato);
        let (x0, x1) = (m.esquerda + 5.0, larg - m.direita - 5.0);
        let (y0, y1) = (m.inferior + CARIMBO_PADRAO_MM + 5.0, alt - m.superior - 5.0);
        let (_, desenho) = p.vista().desenho_da_prancha(*id).expect("desenho");
        for e in &desenho.documento.folhas[0].entidades {
            if e.comuns.camada != camadas::QUADRO {
                continue;
            }
            for (x, y) in pontos_da_entidade(&e.forma) {
                assert!(
                    x >= x0 - EPS && x <= x1 + EPS && y >= y0 - EPS && y <= y1 + EPS,
                    "ponto ({x}, {y}) fora de x [{x0}, {x1}] e y [{y0}, {y1}]"
                );
            }
        }
    }
}

/// Os pontos de uma entidade do quadro (vértices, extremos de linha, ponto de texto).
fn pontos_da_entidade(forma: &Forma2D) -> Vec<(f64, f64)> {
    match forma {
        Forma2D::Polilinha(pl) => pl.vertices.iter().map(|v| (v.x, v.y)).collect(),
        Forma2D::Linha(l) => vec![(l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y)],
        Forma2D::Texto(t) => vec![(t.posicao.x, t.posicao.y)],
        _ => Vec::new(),
    }
}

/// Caso 4: regerar sem mudança mantém as pranchas do índice (mesmo `Id`), o desenho delas não muda, e o
/// caderno não fica marcado como editado.
#[test]
fn regerar_o_indice_sem_mudanca_mantem_ids_desenho_e_nao_marca_editado() {
    let mut p = sessenta_moveis();
    let op = OpcoesDoCadernoDosMoveis::default();
    let pl = plano(&p, &op, &todos());
    let r1 = aplicar_caderno_dos_moveis(&mut p, &pl)
        .expect("aplicar 1")
        .0;
    let indice = r1.pranchas_criadas[..pl.pranchas_de_indice].to_vec();
    let desenhos = |p: &Projeto| -> Vec<serde_json::Value> {
        indice
            .iter()
            .map(|id| {
                let (_, des) = p.vista().desenho_da_prancha(*id).expect("desenho");
                serde_json::to_value(des).expect("json do desenho")
            })
            .collect()
    };
    let antes = desenhos(&p);
    let pl2 = plano(&p, &op, &todos());
    let r2 = aplicar_caderno_dos_moveis(&mut p, &pl2)
        .expect("aplicar 2")
        .0;
    assert_eq!(r2.pranchas_criadas[..pl2.pranchas_de_indice], indice[..]);
    assert_eq!(desenhos(&p), antes, "o desenho do índice não muda");
    assert!(
        pranchas_editadas_do_caderno(&p, TipoDeCaderno::Marcenaria).is_empty(),
        "o caderno não fica marcado como editado"
    );
}

/// Caso 5: um nome de móvel que não cabe na coluna "Móvel" (110 mm) sai cortado com reticências e cabe nela.
#[test]
fn nome_de_movel_comprido_sai_com_reticencias_e_cabe_na_coluna() {
    let longo = "Armário de cozinha com tampo de granito, portas de vidro temperado e gavetas com corrediças telescópicas da linha premium";
    let (mut p, _) = montar(&[Spec {
        amb: "Cozinha",
        codigo: 1,
        nome: longo,
        numero: 1,
        dims: BALCAO,
    }]);
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    let criadas = aplicar_caderno_dos_moveis(&mut p, &pl)
        .expect("aplicar")
        .0
        .pranchas_criadas;
    let linhas = linhas_do_indice(&p, criadas[0]);
    let celula = &linhas[0][1];
    assert!(celula.ends_with('\u{2026}'), "{celula}");
    assert!(longo.starts_with(celula.trim_end_matches('\u{2026}')));
    assert!(largura_do_texto(celula, 2.2) <= 110.0 - 3.0, "{celula}");
}

/// Caso 6: um móvel sem número, chamado "Índice dos móveis", não é confundido com a prancha do índice: sai
/// como "A DEFINIR Índice dos móveis", e os nomes de prancha são todos diferentes.
#[test]
fn movel_sem_numero_chamado_indice_dos_moveis_nao_se_confunde_com_o_indice() {
    let (mut p, _) = montar(&[Spec {
        amb: "Cozinha",
        codigo: 1,
        nome: "Índice dos móveis",
        numero: 0,
        dims: BALCAO,
    }]);
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    let nomes: Vec<&str> = pl
        .plano
        .pranchas
        .iter()
        .map(|pr| pr.nome.as_str())
        .collect();
    assert_eq!(nomes[0], "Índice dos móveis");
    assert_eq!(nomes[1], "A DEFINIR Índice dos móveis");
    let mut unicos = nomes.clone();
    unicos.sort_unstable();
    unicos.dedup();
    assert_eq!(unicos.len(), nomes.len(), "{nomes:?}");
    let criadas = aplicar_caderno_dos_moveis(&mut p, &pl)
        .expect("aplicar")
        .0
        .pranchas_criadas;
    let linhas = linhas_do_indice(&p, criadas[0]);
    assert_eq!(linhas[0][0], "A DEFINIR");
    assert_eq!(linhas[0][1], "Índice dos móveis");
}

/// Caso 7: o caderno da arquitetura e o dos móveis, no mesmo projeto, não se mexem. Gerar ou regerar um não
/// muda as pranchas, os desenhos e as vistas do outro (o JSON de cada um, antes e depois), nas duas ordens.
#[test]
fn caderno_dos_moveis_e_o_de_arquitetura_nao_se_mexem_nas_duas_ordens() {
    for arquitetura_primeiro in [true, false] {
        let (primeiro, segundo) = if arquitetura_primeiro {
            (TipoDeCaderno::Arquitetura, TipoDeCaderno::Marcenaria)
        } else {
            (TipoDeCaderno::Marcenaria, TipoDeCaderno::Arquitetura)
        };
        let mut casa = casa_d7::montar_casa_d7_completa();
        let p = &mut casa.projeto;
        inserir_moveis(
            p,
            &na_casa(&[
                BALCAO_A01,
                Spec {
                    amb: "Cozinha",
                    codigo: 1,
                    nome: "Estante",
                    numero: 2,
                    dims: BALCAO,
                },
            ]),
        );
        gerar_caderno(p, primeiro);
        let editada = pranchas_do_caderno(p, primeiro)[0];
        marcar_prancha_editada(p, editada).expect("marcar a editada");
        for tipo in [segundo, primeiro, segundo] {
            let outro = if tipo == primeiro { segundo } else { primeiro };
            let antes = foto_do_caderno(p, outro);
            assert!(!antes.is_empty(), "{outro:?} tem pranchas");
            gerar_caderno(p, tipo);
            assert_eq!(
                foto_do_caderno(p, outro),
                antes,
                "gerar {tipo:?} mexe no outro caderno ({arquitetura_primeiro})"
            );
        }
    }
}

/// As pranchas do caderno `tipo`, pela ordem do `Id`.
fn pranchas_do_caderno(p: &Projeto, tipo: TipoDeCaderno) -> Vec<Id<Prancha>> {
    let mut ids: Vec<Id<Prancha>> = p
        .pranchas()
        .iter()
        .filter(|(_, pr)| caderno_da_prancha(&pr.carimbo) == Some(tipo))
        .map(|(id, _)| id)
        .collect();
    ids.sort_by_key(|id| id.uuid());
    ids
}

/// O que o caderno `tipo` tem no projeto, em JSON: cada prancha, o desenho dela e as vistas que o desenho mostra.
fn foto_do_caderno(p: &Projeto, tipo: TipoDeCaderno) -> Vec<serde_json::Value> {
    pranchas_do_caderno(p, tipo)
        .into_iter()
        .map(|id| {
            let prancha = p.obter(id).expect("prancha");
            let (_, des) = p.vista().desenho_da_prancha(id).expect("desenho");
            let vistas: Vec<serde_json::Value> = des
                .documento
                .folhas
                .iter()
                .flat_map(|f| f.entidades.iter())
                .filter_map(|e| match &e.forma {
                    Forma2D::Janela(j) => j
                        .vista
                        .and_then(|v| p.obter(v))
                        .map(|d| serde_json::to_value(d).expect("json da vista")),
                    _ => None,
                })
                .collect();
            serde_json::json!({
                "prancha": serde_json::to_value(prancha).expect("json da prancha"),
                "desenho": serde_json::to_value(des).expect("json do desenho"),
                "vistas": vistas,
            })
        })
        .collect()
}

/// Gera e aplica o caderno `tipo` com as opções padrão (a arquitetura com o plano padrão).
fn gerar_caderno(p: &mut Projeto, tipo: TipoDeCaderno) {
    match tipo {
        TipoDeCaderno::Arquitetura => {
            let plano_arq = gerar(p, &OpcoesDoCaderno::default());
            aplicar(p, &plano_arq).expect("aplicar a arquitetura");
        }
        TipoDeCaderno::Marcenaria => {
            let pl = plano(p, &OpcoesDoCadernoDosMoveis::default(), &todos());
            aplicar_caderno_dos_moveis(p, &pl).expect("aplicar os móveis");
        }
    }
}

/// Uma chapa extra do móvel, na posição `pos` (mm, do canto do móvel) e com as medidas `(c, l, e)` (mm).
fn peca_extra(
    p: &mut Projeto,
    m: Id<Movel>,
    papel: Papel,
    pos: (f64, f64, f64),
    (c, l, e): (f64, f64, f64),
) -> Id<Chapa> {
    let mat = material(p);
    let mut ch = chapa(
        m,
        mat,
        papel,
        c,
        l,
        Transformacao::translacao(pos.0, pos.1, pos.2),
    );
    ch.espessura = comum_vistas::mm(e);
    inserir(p, ch)
}

/// Caso 8: uma peça que nenhuma vista mostra (pequena, dentro da base, fora do plano de corte) entra no aviso
/// do móvel como "sem balão em nenhuma vista: N". Uma prateleira que só aparece na interna (a 400 mm do chão)
/// não entra: ela tem balão lá.
#[test]
fn peca_que_nenhuma_vista_mostra_vai_ao_aviso_e_a_que_so_sai_na_interna_nao() {
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let m = ids[0];
    let escondida = peca_extra(
        &mut p,
        m,
        Papel::Divisoria,
        (100.0, 100.0, 5.0),
        (10.0, 10.0, 10.0),
    );
    let prateleira = peca_extra(
        &mut p,
        m,
        Papel::PrateleiraFixa,
        (18.0, 0.0, 400.0),
        (764.0, 540.0, 18.0),
    );
    numerar_chapas(&mut p, m);
    let n_escondida = p.obter(escondida).expect("a peça escondida").numero;
    let n_prateleira = p.obter(prateleira).expect("a prateleira").numero;
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    let aviso = pl
        .plano
        .avisos
        .iter()
        .find(|a| a.starts_with("A-01 Armário: ") && a.contains("sem balão em nenhuma vista"))
        .expect("aviso do móvel com a peça sem balão");
    assert!(
        aviso.ends_with(&format!("sem balão em nenhuma vista: {n_escondida}.")),
        "a lista tem de ser só a peça {n_escondida} (prateleira {n_prateleira} tem balão): {aviso}"
    );
}

/// Sobra da 2c: numa folha pequena em pé (A3 retrato, 297 mm de largura) o índice encolhe as colunas
/// pelo mesmo fator (a soma de 320 mm não cabe), e nada sai da área útil. As linhas continuam lá.
#[test]
fn indice_em_a3_retrato_encolhe_as_colunas_e_fica_na_area_util() {
    const EPS: f64 = 1e-6;
    let specs = [
        Spec {
            amb: "Cozinha",
            codigo: 1,
            nome: "Balcão A",
            numero: 1,
            dims: BALCAO,
        },
        Spec {
            amb: "Cozinha",
            codigo: 1,
            nome: "Torre B",
            numero: 2,
            dims: TORRE,
        },
    ];
    let (mut p, _) = montar(&specs);
    let opcoes = OpcoesDoCadernoDosMoveis {
        folhas: vec![FormatoDaPrancha::Normalizado {
            serie: SerieDePapel::A3,
            orientacao: Orientacao::Retrato,
        }],
        ..Default::default()
    };
    let pl = plano(&p, &opcoes, &todos());
    assert_eq!(
        pl.pranchas_de_indice, 1,
        "dois móveis cabem numa prancha de índice"
    );
    let criadas = aplicar_caderno_dos_moveis(&mut p, &pl)
        .expect("aplicar")
        .0
        .pranchas_criadas;

    let prancha = p.obter(criadas[0]).expect("índice");
    let (larg, alt) = prancha.formato.dimensoes();
    let m = MargensDaPrancha::nbr_10068(&prancha.formato);
    let (x0, x1) = (m.esquerda + 5.0, larg - m.direita - 5.0);
    let (y0, y1) = (m.inferior + CARIMBO_PADRAO_MM + 5.0, alt - m.superior - 5.0);
    let (_, desenho) = p.vista().desenho_da_prancha(criadas[0]).expect("desenho");
    let mut quadro: Vec<(f64, f64)> = Vec::new();
    for e in &desenho.documento.folhas[0].entidades {
        if e.comuns.camada == camadas::QUADRO {
            quadro.extend(pontos_da_entidade(&e.forma));
        }
    }
    assert!(!quadro.is_empty(), "o índice desenha o quadro");
    for &(x, y) in &quadro {
        assert!(
            x >= x0 - EPS && x <= x1 + EPS && y >= y0 - EPS && y <= y1 + EPS,
            "ponto ({x}, {y}) fora da área útil"
        );
    }
    // Encolheu: a folha tem menos de 320 mm úteis, e o quadro cabe nela inteiro, do canto da área útil
    // até a sua borda direita (a largura útil, sem passar dela).
    let min_x = quadro.iter().map(|q| q.0).fold(f64::INFINITY, f64::min);
    let max_x = quadro.iter().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max);
    let largura_util = x1 - x0;
    assert!(
        largura_util < 320.0,
        "a folha é mais estreita que o quadro original"
    );
    assert!(
        (max_x - min_x - largura_util).abs() < 0.01,
        "quadro de {} mm, esperado {} mm (a largura útil)",
        max_x - min_x,
        largura_util
    );
    let linhas = linhas_do_indice(&p, criadas[0]);
    assert_eq!(linhas.len(), 2, "as duas linhas continuam no índice");
    assert_eq!(linhas[0][0], "A-01");
    assert_eq!(linhas[1][0], "A-02");
}

/// Sobra da 2c: medida decimal no índice. Um móvel de 535,8 mm de altura sai com uma casa, com vírgula.
#[test]
fn medida_decimal_sai_com_virgula_no_indice() {
    let specs = [Spec {
        amb: "Cozinha",
        codigo: 1,
        nome: "Nicho C",
        numero: 1,
        dims: (600.0, 578.0, 535.8),
    }];
    let (mut p, _) = montar(&specs);
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    let criadas = aplicar_caderno_dos_moveis(&mut p, &pl)
        .expect("aplicar")
        .0
        .pranchas_criadas;
    let linhas = linhas_do_indice(&p, criadas[0]);
    assert_eq!(linhas.len(), 1);
    // A caixa leva a porta da frente (578 de corpo vira 596), como na externa e no índice da 2c.
    assert_eq!(
        linhas[0][3], "600 x 535,8 x 596",
        "L x A x P com a casa decimal"
    );
}

// ---------------------------------------------------------------------------------------
// M5b, correções da revisão 1, parte A: o registro dos móveis no carimbo, as pendências de móvel
// que mudou ou foi apagado, a janela da prancha editada e os nomes únicos
// ---------------------------------------------------------------------------------------

/// Chave do registro dos móveis no carimbo das pranchas (`CAMPO_MOVEIS_DO_CADERNO`).
const REGISTRO_DOS_MOVEIS: &str = "MOVEIS_DO_CADERNO";

/// As pendências do caderno dos móveis no projeto (o que trava o PDF final).
fn pendencias_m(p: &Projeto) -> Vec<Pendencia> {
    pendencias_do_caderno(p, TipoDeCaderno::Marcenaria)
}

/// As pendências de móvel que mudou (ou foi apagado) depois de gerar o caderno.
fn de_mudanca(p: &Projeto) -> Vec<Pendencia> {
    pendencias_m(p)
        .into_iter()
        .filter(|x| x.tipo == TipoDePendencia::MovelMudou)
        .collect()
}

/// O caderno dos móveis passa na exportação final (sem rascunho)?
fn exporta_final(p: &Projeto) -> bool {
    let ids = pranchas_do_caderno(p, TipoDeCaderno::Marcenaria);
    exportar_pdf_do_caderno(
        p,
        TipoDeCaderno::Marcenaria,
        &ids,
        &OpcoesDaPrancha::default(),
        &OpcoesDoPdf::default(),
        false,
    )
    .is_ok()
}

/// Gera e aplica o caderno dos móveis (todos os móveis) com as opções dadas.
fn regerar(p: &mut Projeto, op: &OpcoesDoCadernoDosMoveis) -> PlanoDoCadernoDosMoveis {
    let pl = plano(p, op, &todos());
    aplicar_caderno_dos_moveis(p, &pl).expect("aplicar");
    pl
}

/// Para cada prancha do caderno dos móveis que leva o registro: (entradas, tamanho do campo em caracteres).
/// Cada chave do registro dos móveis (`MOVEIS_DO_CADERNO`, `MOVEIS_DO_CADERNO_2`...) de cada prancha do caderno:
/// quantos móveis e quantos caracteres ela leva.
fn registros(p: &Projeto) -> Vec<(usize, usize)> {
    pranchas_do_caderno(p, TipoDeCaderno::Marcenaria)
        .into_iter()
        .flat_map(|id| {
            let campos = p
                .obter(id)
                .map(|pr| pr.carimbo.campos.clone())
                .unwrap_or_default();
            campos
                .into_iter()
                .filter(|(k, _)| {
                    k == REGISTRO_DOS_MOVEIS
                        || k.strip_prefix(REGISTRO_DOS_MOVEIS)
                            .and_then(|r| r.strip_prefix('_'))
                            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                })
                .map(|(_, texto)| (texto.split(',').count(), texto.chars().count()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Quantos móveis o registro do projeto leva, somando as pranchas do caderno.
fn total_no_registro(p: &Projeto) -> usize {
    registros(p).iter().map(|(n, _)| n).sum()
}

/// As pranchas (nomes) em que o móvel `m` aparece no plano.
fn pranchas_do_movel_no_plano(pl: &PlanoDoCadernoDosMoveis, m: Id<Movel>) -> Vec<String> {
    pl.moveis
        .iter()
        .find(|x| x.movel == m)
        .expect("móvel no caderno")
        .pranchas
        .iter()
        .map(|&i| pl.plano.pranchas[i].nome.clone())
        .collect()
}

/// Uma peça nova do móvel, deslocada `x` mm no eixo X, com o número seguinte ao das outras.
fn peca_em(p: &mut Projeto, m: Id<Movel>, x: f64) {
    let mat = material(p);
    inserir(
        p,
        chapa(
            m,
            mat,
            Papel::Divisoria,
            300.0,
            500.0,
            Transformacao::translacao(x, 0.0, 0.0),
        ),
    );
    numerar_chapas(p, m);
}

/// Só as vistas que a prancha de "não cabe" (sem peças, sem vistas): só o índice fica.
fn so_indice() -> OpcoesDoCadernoDosMoveis {
    OpcoesDoCadernoDosMoveis {
        incluir_externa: false,
        incluir_interna: false,
        incluir_corte: false,
        incluir_quadro_de_pecas: false,
        incluir_quadro_de_ferragens: false,
        ..OpcoesDoCadernoDosMoveis::default()
    }
}

/// A prancha do caderno que leva a vista de nome `nome`.
fn prancha_com_vista(p: &Projeto, nome: &str) -> Id<Prancha> {
    pranchas_do_caderno(p, TipoDeCaderno::Marcenaria)
        .into_iter()
        .find(|id| {
            p.vista().desenho_da_prancha(*id).is_some_and(|(_, d)| {
                d.documento
                    .folhas
                    .iter()
                    .flat_map(|f| f.entidades.iter())
                    .any(|e| match &e.forma {
                        Forma2D::Janela(j) => j
                            .vista
                            .and_then(|v| p.obter(v))
                            .is_some_and(|def| def.nome == nome),
                        _ => false,
                    })
            })
        })
        .expect("prancha com a vista")
}

/// M5b 1a, teste 1: uma peça a mais deixa o móvel "mudou" e trava o PDF final; regerar resolve.
#[test]
fn peca_nova_deixa_o_movel_mudou_e_regerar_resolve() {
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let op = OpcoesDoCadernoDosMoveis::default();
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty());
    assert!(exporta_final(&p));

    acrescentar_pecas(&mut p, ids[0], 1);
    let mud = de_mudanca(&p);
    assert_eq!(mud.len(), 1, "{mud:?}");
    assert_eq!(mud[0].objeto, Some(IdQualquer::de(ids[0])));
    assert_eq!(
        mud[0].descricao,
        "O móvel A-01 Armário mudou depois de gerar o caderno dos móveis; gere o caderno de novo com ele marcado."
    );
    assert!(!exporta_final(&p), "o PDF final recusa o caderno velho");

    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty());
    assert!(exporta_final(&p));
}

/// M5b 1a, teste 1 (continuação): nome, material e ferragem mudam o móvel; a posição na parede não.
#[test]
fn nome_material_e_ferragem_mudam_o_movel_e_a_posicao_nao() {
    let op = OpcoesDoCadernoDosMoveis::default();

    // Nome.
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    p.transacao("nome", |tx| {
        tx.alterar(ids[0], |m: &mut Movel| m.nome = "Estante".to_owned())
    })
    .expect("nome");
    assert_eq!(de_mudanca(&p).len(), 1, "o nome muda o móvel");
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty());

    // Material: todas as chapas do móvel passam a outro material.
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    let nova = material(&mut p);
    let chapas: Vec<Id<Chapa>> = p.chapas_do_movel(ids[0]).map(|(id, _)| id).collect();
    p.transacao("material", |tx| {
        for id in &chapas {
            tx.alterar(*id, |c: &mut Chapa| c.material = nova)?;
        }
        Ok(())
    })
    .expect("material");
    assert_eq!(de_mudanca(&p).len(), 1, "o material muda o móvel");
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty());

    // Ferragem: a primeira põe o móvel "mudou"; depois de regerar, a posição dela também muda.
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    let item = inserir(
        &mut p,
        ItemFerragem {
            forma: Default::default(),
            nome: "Corrediça telescópica".into(),
            codigo: "COR-TEL".into(),
            revisao: 1,
            tipo: "corrediça".into(),
            unidade: "un".into(),
            pecas_por_unidade: 2,
            codigos_externos: Default::default(),
            regra: RegraFuracao::corredica_telescopica(),
            conferido_em: None,
        },
    );
    let chapas: Vec<Id<Chapa>> = p.chapas_do_movel(ids[0]).map(|(id, _)| id).collect();
    let ferragem = p
        .transacao("ferragem", |tx| {
            Ok(tx.inserir(FerragemAplicada {
                movel: ids[0],
                item,
                origem: Origem::Manual,
                chapas: chapas.iter().take(2).copied().collect(),
                posicao: Medida::ZERO,
                afastamento: None,
                comprimento_nominal: Some(mm(350.0)),
                etiquetas: Vec::new(),
            }))
        })
        .expect("ferragem")
        .0;
    assert_eq!(de_mudanca(&p).len(), 1, "a ferragem nova muda o móvel");
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty());
    p.transacao("posição da ferragem", |tx| {
        tx.alterar(ferragem, |f: &mut FerragemAplicada| f.posicao = mm(20.0))
    })
    .expect("posição da ferragem");
    assert_eq!(
        de_mudanca(&p).len(),
        1,
        "a posição da ferragem muda o móvel"
    );
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty());

    // Posição do móvel na parede: não entra na digital.
    mover_movel(&mut p, ids[0], 500.0, 0.0);
    assert!(de_mudanca(&p).is_empty(), "só a posição não é mudança");
}

/// Um passo do caso da tabela: prepara ou muda o móvel `m` do projeto.
type Passo = fn(&mut Projeto, Id<Movel>);

fn nada(_: &mut Projeto, _: Id<Movel>) {}

/// Uma ferragem com o item de catálogo dela, no móvel (antes do caderno, para a digital já a ter).
fn com_ferragem(p: &mut Projeto, m: Id<Movel>) {
    let item = inserir(
        p,
        ItemFerragem {
            forma: Default::default(),
            nome: "Corrediça telescópica".into(),
            codigo: "COR-TEL".into(),
            revisao: 1,
            tipo: "corrediça".into(),
            unidade: "un".into(),
            pecas_por_unidade: 2,
            codigos_externos: Default::default(),
            regra: RegraFuracao::corredica_telescopica(),
            conferido_em: None,
        },
    );
    let chapas: Vec<Id<Chapa>> = p.chapas_do_movel(m).map(|(id, _)| id).collect();
    p.transacao("ferragem", |tx| {
        Ok(tx.inserir(FerragemAplicada {
            movel: m,
            item,
            origem: Origem::Manual,
            chapas: chapas.iter().take(2).copied().collect(),
            posicao: Medida::ZERO,
            afastamento: None,
            comprimento_nominal: Some(mm(350.0)),
            etiquetas: Vec::new(),
        }))
    })
    .expect("ferragem");
}

/// A primeira chapa do móvel (a da tabela muda a medida, a fita, a usinagem e o material dela).
fn primeira_chapa(p: &Projeto, m: Id<Movel>) -> Id<Chapa> {
    p.chapas_do_movel(m).next().expect("chapa do móvel").0
}

/// Uma receita de um trecho, com caixa de dados inventados (o móvel do teste não tem receita de início).
fn receita_de_um_trecho(p: &mut Projeto) -> Receita {
    let mat = material(p);
    let caixa = Caixa {
        largura: mm(450.0),
        altura: mm(720.0),
        profundidade: mm(560.0),
        material_caixa: mat,
        material_fundo: mat,
        material_frente: mat,
        material_fita_caixa: None,
        material_fita_frente: None,
        tampo: Tampo::Travessas { largura: mm(80.0) },
        base: Base::Pes {
            altura: mm(100.0),
            recuo_rodape: mm(50.0),
        },
        lateral_a_vista: [false, false],
    };
    Receita::um_trecho(
        1,
        caixa,
        Vao {
            no: 0,
            conteudo: Conteudo::Livre(Vec::new()),
        },
        Vec::new(),
        PadraoConstrutivo::default(),
        1,
    )
}

fn preparo_receita(p: &mut Projeto, m: Id<Movel>) {
    let receita = receita_de_um_trecho(p);
    p.transacao("receita", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.receita = Some(receita))
    })
    .expect("receita");
}

/// M5b, correções 2, item 2: a receita muda de verdade só quando muda um trecho (a caixa, aqui).
fn muda_receita(p: &mut Projeto, m: Id<Movel>) {
    p.transacao("receita", |tx| {
        tx.alterar(m, |mv: &mut Movel| {
            if let Some(r) = mv.receita.as_mut() {
                r.trechos[0].caixa.largura = mm(451.0);
            }
        })
    })
    .expect("receita");
}

/// O próximo nó da receita sai da digital: muda só o contador, o desenho é o mesmo.
fn muda_proximo_no(p: &mut Projeto, m: Id<Movel>) {
    p.transacao("próximo nó", |tx| {
        tx.alterar(m, |mv: &mut Movel| {
            if let Some(r) = mv.receita.as_mut() {
                r.proximo_no += 1;
            }
        })
    })
    .expect("próximo nó");
}

/// O motor da receita sai da digital: muda só o número da versão que gerou as chapas.
fn muda_motor(p: &mut Projeto, m: Id<Movel>) {
    p.transacao("motor", |tx| {
        tx.alterar(m, |mv: &mut Movel| {
            if let Some(r) = mv.receita.as_mut() {
                r.motor += 1;
            }
        })
    })
    .expect("motor");
}

/// Um móvel com um tubo de cabideiro (a ferragem cuja regra é o tubo), com o item de catálogo dela.
fn preparo_tubo(p: &mut Projeto, m: Id<Movel>) {
    com_ferragem(p, m);
    let item = p
        .ferragens()
        .iter()
        .find(|(_, f)| f.movel == m)
        .map(|(_, f)| f.item)
        .expect("ferragem do móvel");
    p.transacao("tubo", |tx| {
        tx.alterar(item, |i: &mut ItemFerragem| {
            i.regra = RegraFuracao::TuboCabideiro(modelo::RegraTuboCabideiro::default())
        })
    })
    .expect("tubo");
}

/// O item da ferragem vira suporte de cabideiro: a vista lê essa regra, então a digital sai (M5b, correções 3, item 9).
fn muda_para_suporte_cabideiro(p: &mut Projeto, m: Id<Movel>) {
    let item = p
        .ferragens()
        .iter()
        .find(|(_, f)| f.movel == m)
        .map(|(_, f)| f.item)
        .expect("ferragem do móvel");
    p.transacao("suporte de cabideiro", |tx| {
        tx.alterar(item, |i: &mut ItemFerragem| {
            i.regra = RegraFuracao::suporte_cabideiro()
        })
    })
    .expect("suporte de cabideiro");
}

/// A largura da seção do tubo é lida pelas vistas: sai na digital (decisão 31 e M5b correções 2, item 2).
fn muda_largura_secao_do_tubo(p: &mut Projeto, m: Id<Movel>) {
    let item = p
        .ferragens()
        .iter()
        .find(|(_, f)| f.movel == m)
        .map(|(_, f)| f.item)
        .expect("ferragem do móvel");
    p.transacao("largura do tubo", |tx| {
        tx.alterar(item, |i: &mut ItemFerragem| {
            if let RegraFuracao::TuboCabideiro(r) = &mut i.regra {
                r.largura_secao = mm(31.0);
            }
        })
    })
    .expect("largura do tubo");
}

/// Uma etiqueta na chapa: não é desenho, e a digital a deixa de fora.
fn poe_etiqueta_na_chapa(p: &mut Projeto, m: Id<Movel>) {
    let chapa = primeira_chapa(p, m);
    p.transacao("etiqueta da chapa", |tx| {
        let etiqueta = tx.inserir(modelo::Etiqueta {
            nome: "Conferida".into(),
            cor: [0, 200, 0],
            visivel: true,
        });
        tx.alterar(chapa, |c: &mut Chapa| c.etiquetas.push(etiqueta))
    })
    .expect("etiqueta da chapa");
}

/// Uma etiqueta na ferragem aplicada: não é desenho, e a digital a deixa de fora.
fn poe_etiqueta_na_ferragem(p: &mut Projeto, m: Id<Movel>) {
    let ferragem = p
        .ferragens()
        .iter()
        .find(|(_, f)| f.movel == m)
        .map(|(id, _)| id)
        .expect("ferragem do móvel");
    p.transacao("etiqueta da ferragem", |tx| {
        let etiqueta = tx.inserir(modelo::Etiqueta {
            nome: "Conferida".into(),
            cor: [0, 200, 0],
            visivel: true,
        });
        tx.alterar(ferragem, |f: &mut FerragemAplicada| {
            f.etiquetas.push(etiqueta)
        })
    })
    .expect("etiqueta da ferragem");
}

/// Um recorte de canto na primeira chapa, com fita numa das arestas que ele cria (as que o desenho e o
/// quadro leem, `arestas_de_recorte`). A fita é um material de verdade do projeto.
fn preparo_recorte(p: &mut Projeto, m: Id<Movel>) {
    let fita = inserir(
        p,
        Material {
            nome: "Fita de recorte".into(),
            codigo: "FITA-REC".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Fita {
                largura: mm(22.0),
                espessura: Medida::de_um(450),
                combina_com: None,
            },
            cor: None,
            textura: None,
            aparencia: None,
        },
    );
    let chapa = primeira_chapa(p, m);
    let ponto = |x: f64, y: f64| modelo::Ponto2 { x: mm(x), y: mm(y) };
    p.transacao("recorte", |tx| {
        tx.alterar(chapa, |c: &mut Chapa| {
            c.usinagens.push(Usinagem::Recorte {
                contorno: vec![
                    ponto(0.0, 0.0),
                    ponto(50.0, 0.0),
                    ponto(50.0, 50.0),
                    ponto(0.0, 50.0),
                ],
                origem: OrigemUsinagem::Manual,
                fita: Some(fita),
            })
        })
    })
    .expect("recorte");
}

/// O nome do material da fita do recorte muda: a aresta que ele cria aparece com outro nome no quadro.
fn muda_nome_do_material_do_recorte(p: &mut Projeto, m: Id<Movel>) {
    let chapa = primeira_chapa(p, m);
    let fita = p
        .chapas()
        .obter(chapa)
        .and_then(|c| {
            c.usinagens.iter().find_map(|u| match u {
                Usinagem::Recorte { fita, .. } => *fita,
                _ => None,
            })
        })
        .expect("fita do recorte");
    p.transacao("nome da fita do recorte", |tx| {
        tx.alterar(fita, |x: &mut Material| {
            x.nome = "Fita de recorte 2".to_owned()
        })
    })
    .expect("nome da fita do recorte");
}

fn muda_nome(p: &mut Projeto, m: Id<Movel>) {
    p.transacao("nome", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.nome = "Estante".to_owned())
    })
    .expect("nome");
}

fn muda_numero(p: &mut Projeto, m: Id<Movel>) {
    ajustar_numero(p, m, 7);
}

fn muda_ajuste(p: &mut Projeto, m: Id<Movel>) {
    let mat = material(p);
    p.transacao("ajuste", |tx| {
        tx.alterar(m, |mv: &mut Movel| {
            mv.ajustes.push(Ajuste {
                alvo: Alvo::Chapa(Chave::nova(1, Papel::Base, 0)),
                mudanca: Mudanca::Material(mat),
            })
        })
    })
    .expect("ajuste");
}

fn muda_bancada(p: &mut Projeto, m: Id<Movel>) {
    let mat = material(p);
    p.transacao("bancada", |tx| {
        tx.alterar(m, |mv: &mut Movel| {
            mv.bancada = Some(BancadaVisual::com_material(mat))
        })
    })
    .expect("bancada");
}

fn muda_medida_da_chapa(p: &mut Projeto, m: Id<Movel>) {
    let chapa = primeira_chapa(p, m);
    p.transacao("medida", |tx| {
        tx.alterar(chapa, |c: &mut Chapa| c.comprimento = mm(301.0))
    })
    .expect("medida");
}

fn muda_fita_da_chapa(p: &mut Projeto, m: Id<Movel>) {
    let chapa = primeira_chapa(p, m);
    let fita = inserir(
        p,
        Material {
            nome: "Fita branca".into(),
            codigo: "FITA-BR".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Fita {
                largura: mm(22.0),
                espessura: Medida::de_um(450),
                combina_com: None,
            },
            cor: None,
            textura: None,
            aparencia: None,
        },
    );
    p.transacao("fita", |tx| {
        tx.alterar(chapa, |c: &mut Chapa| c.fitas.c1 = Some(fita))
    })
    .expect("fita");
}

fn muda_usinagem_da_chapa(p: &mut Projeto, m: Id<Movel>) {
    let chapa = primeira_chapa(p, m);
    p.transacao("usinagem", |tx| {
        tx.alterar(chapa, |c: &mut Chapa| {
            c.usinagens.push(Usinagem::Furo {
                face: Face::Principal,
                x: mm(100.0),
                y: mm(100.0),
                diametro: mm(5.0),
                profundidade: mm(10.0),
                passante: false,
                escareado: false,
                origem: OrigemUsinagem::Manual,
            })
        })
    })
    .expect("usinagem");
}

fn muda_posicao_da_ferragem(p: &mut Projeto, m: Id<Movel>) {
    let ferragem = p
        .ferragens()
        .iter()
        .find(|(_, f)| f.movel == m)
        .map(|(id, _)| id)
        .expect("ferragem do móvel");
    p.transacao("posição da ferragem", |tx| {
        tx.alterar(ferragem, |f: &mut FerragemAplicada| f.posicao = mm(20.0))
    })
    .expect("posição da ferragem");
}

fn muda_nome_do_material(p: &mut Projeto, m: Id<Movel>) {
    let material_da_chapa = p
        .chapas_do_movel(m)
        .next()
        .map(|(_, c)| c.material)
        .expect("chapa do móvel");
    p.transacao("nome do material", |tx| {
        tx.alterar(material_da_chapa, |x: &mut Material| {
            x.nome = "MDF 15,5".to_owned()
        })
    })
    .expect("nome do material");
}

fn muda_nome_do_item(p: &mut Projeto, m: Id<Movel>) {
    let item = p
        .ferragens()
        .iter()
        .find(|(_, f)| f.movel == m)
        .map(|(_, f)| f.item)
        .expect("ferragem do móvel");
    p.transacao("nome do item", |tx| {
        tx.alterar(item, |i: &mut ItemFerragem| {
            i.nome = "Corrediça com amortecedor".to_owned()
        })
    })
    .expect("nome do item");
}

fn muda_codigo_do_ambiente(p: &mut Projeto, m: Id<Movel>) {
    let ambiente = p.moveis().obter(m).expect("móvel").ambiente;
    ajustar_codigo(p, ambiente, 9);
}

fn move_o_movel(p: &mut Projeto, m: Id<Movel>) {
    mover_movel(p, m, 500.0, 0.0);
}

fn poe_etiqueta_no_movel(p: &mut Projeto, m: Id<Movel>) {
    p.transacao("etiqueta", |tx| {
        let etiqueta = tx.inserir(modelo::Etiqueta {
            nome: "Montado".into(),
            cor: [0, 128, 255],
            visivel: true,
        });
        tx.alterar(m, |mv: &mut Movel| mv.etiquetas.push(etiqueta))
    })
    .expect("etiqueta");
}

/// M5b, correções 1c, item 4: a tabela do que a digital leva. Cada caso gera o caderno com o móvel de antes,
/// muda o móvel e confere: ou ele vira "mudou" (uma pendência, e regerar resolve), ou nada muda (posição e
/// etiquetas do móvel, que a digital deixa de fora). O `preparo` roda antes do caderno.
#[test]
fn digital_muda_so_com_o_que_o_caderno_desenha() {
    // (o que muda, preparo, mudança, se o móvel vira "mudou")
    let casos: [(&str, Passo, Passo, bool); 23] = [
        ("nome", nada, muda_nome, true),
        ("número", nada, muda_numero, true),
        ("receita (trecho)", preparo_receita, muda_receita, true),
        ("motor da receita", preparo_receita, muda_motor, false),
        (
            "próximo nó da receita",
            preparo_receita,
            muda_proximo_no,
            false,
        ),
        (
            "largura da seção do tubo",
            preparo_tubo,
            muda_largura_secao_do_tubo,
            true,
        ),
        ("etiqueta da chapa", nada, poe_etiqueta_na_chapa, false),
        (
            "etiqueta da ferragem",
            com_ferragem,
            poe_etiqueta_na_ferragem,
            false,
        ),
        (
            "nome do material da aresta de recorte",
            preparo_recorte,
            muda_nome_do_material_do_recorte,
            true,
        ),
        ("ajuste", nada, muda_ajuste, true),
        ("bancada", nada, muda_bancada, true),
        ("medida da chapa", nada, muda_medida_da_chapa, true),
        ("fita da chapa", nada, muda_fita_da_chapa, true),
        ("usinagem da chapa", nada, muda_usinagem_da_chapa, true),
        ("ferragem nova", nada, com_ferragem, true),
        (
            "item vira suporte de cabideiro",
            com_ferragem,
            muda_para_suporte_cabideiro,
            true,
        ),
        (
            "posição da ferragem",
            com_ferragem,
            muda_posicao_da_ferragem,
            true,
        ),
        ("nome do material", nada, muda_nome_do_material, true),
        ("nome do item", com_ferragem, muda_nome_do_item, true),
        ("código do ambiente", nada, muda_codigo_do_ambiente, true),
        ("posição do móvel", nada, move_o_movel, false),
        ("etiqueta do móvel", nada, poe_etiqueta_no_movel, false),
        ("nada", nada, nada, false),
    ];
    let op = OpcoesDoCadernoDosMoveis::default();
    for (o_que, preparo, mudanca, muda) in casos {
        let (mut p, ids) = montar(&[BALCAO_A01]);
        let m = ids[0];
        preparo(&mut p, m);
        regerar(&mut p, &op);
        assert!(de_mudanca(&p).is_empty(), "{o_que}: antes da mudança");
        mudanca(&mut p, m);
        let mud = de_mudanca(&p);
        if muda {
            assert_eq!(mud.len(), 1, "{o_que} tem de mudar o móvel: {mud:?}");
            assert_eq!(mud[0].objeto, Some(IdQualquer::de(m)), "{o_que}");
            regerar(&mut p, &op);
            assert!(de_mudanca(&p).is_empty(), "{o_que}: regerar resolve");
        } else {
            assert!(mud.is_empty(), "{o_que} não tem de mudar o móvel: {mud:?}");
        }
    }
}

/// M5b 1a, teste 2: móvel sem peças que ganha peças fica "mudou"; apagar o móvel vira a pendência de
/// apagado; regerar resolve as duas.
#[test]
fn movel_sem_pecas_que_ganha_pecas_muda_e_apagar_vira_apagado() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            nome: "Estante",
            numero: 2,
            ..BALCAO_A01
        },
    ]);
    tirar_chapas(&mut p, ids[0]);
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty(), "sem peça não é mudança");

    acrescentar_pecas(&mut p, ids[0], 1);
    let mud = de_mudanca(&p);
    assert_eq!(mud.len(), 1, "{mud:?}");
    assert_eq!(mud[0].objeto, Some(IdQualquer::de(ids[0])));
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty());

    remover_movel(&mut p, ids[1]);
    let mud = de_mudanca(&p);
    assert_eq!(mud.len(), 1, "{mud:?}");
    assert_eq!(
        mud[0].descricao,
        "Um móvel do caderno foi apagado; gere o caderno dos móveis de novo ou apague as pranchas \"A-02 Estante\", \"A-02 Estante (2)\"."
    );
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty());
}

/// M5b 1a, teste 3: 45 móveis sem peças entram no registro (sem limite de 40); dar peças a 40 deixa 5 travando.
#[test]
fn quarenta_e_cinco_moveis_sem_pecas_entram_no_registro_e_o_pdf_trava_pelos_que_sobram() {
    let specs: Vec<Spec> = (1..=45u32)
        .map(|n| Spec {
            numero: n,
            ..BALCAO_A01
        })
        .collect();
    let (mut p, ids) = montar(&specs);
    for m in &ids {
        tirar_chapas(&mut p, *m);
    }
    let op = OpcoesDoCadernoDosMoveis::default();
    regerar(&mut p, &op);
    assert_eq!(total_no_registro(&p), 45);
    let sem_peca = |p: &Projeto| {
        pendencias_m(p)
            .iter()
            .filter(|x| x.campo == "peças")
            .count()
    };
    assert_eq!(sem_peca(&p), 45);

    for m in ids.iter().take(40) {
        acrescentar_pecas(&mut p, *m, 1);
    }
    regerar(&mut p, &op);
    assert_eq!(sem_peca(&p), 5, "os outros 5 ainda travam");
    assert!(!exporta_final(&p));
    assert_eq!(total_no_registro(&p), 45);
}

/// M5b 1a, teste 4: caderno só com índice trava por móvel sem número e por peça sem número; dar o número e
/// regerar libera. Sem índice e sem prancha, o aviso.
#[test]
fn caderno_so_com_indice_trava_por_numero_e_por_peca_sem_numero() {
    let op = so_indice();
    // Móvel sem número.
    let (mut p, ids) = montar(&[BALCAO_A01]);
    p.transacao("sem número", |tx| {
        tx.alterar(ids[0], |m: &mut Movel| m.numero = 0)
    })
    .expect("sem número");
    let pl = regerar(&mut p, &op);
    assert_eq!(
        pl.pranchas_de_indice,
        pl.plano.pranchas.len(),
        "só o índice"
    );
    assert!(pendencias_m(&p).iter().any(|x| x.campo == "numero"));
    assert!(!exporta_final(&p));
    ajustar_numero(&mut p, ids[0], 1);
    regerar(&mut p, &op);
    assert!(!pendencias_m(&p).iter().any(|x| x.campo == "numero"));
    assert!(exporta_final(&p));

    // Peça sem número: a transação dá número às peças zeradas, então só o JSON antigo traz uma assim.
    let (p0, ids) = montar(&[BALCAO_A01]);
    let dono = serde_json::to_value(ids[0]).expect("id do móvel");
    let mut p = sem_campo_no_json(&p0, "numero", &|m| {
        m.get("movel") == Some(&dono) && m.contains_key("comprimento")
    });
    let pl = regerar(&mut p, &op);
    assert_eq!(
        pl.pranchas_de_indice,
        pl.plano.pranchas.len(),
        "só o índice"
    );
    assert!(
        pendencias_m(&p)
            .iter()
            .any(|x| x.campo == "numero das peças")
    );
    assert!(!exporta_final(&p));
    numerar_chapas(&mut p, ids[0]);
    regerar(&mut p, &op);
    assert!(exporta_final(&p));
}

/// M5b 1a, teste 4 (continuação): sem índice, o móvel sem peças vai para a primeira prancha do plano; sem
/// prancha nenhuma, sai o aviso.
#[test]
fn sem_indice_o_movel_sem_prancha_vai_a_primeira_prancha_ou_vira_aviso() {
    let sem_indice = OpcoesDoCadernoDosMoveis {
        incluir_indice: false,
        ..OpcoesDoCadernoDosMoveis::default()
    };
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            nome: "Estante",
            numero: 2,
            ..BALCAO_A01
        },
    ]);
    tirar_chapas(&mut p, ids[1]);
    let pl = plano(&p, &sem_indice, &todos());
    assert!(
        !pl.plano.avisos.iter().any(|a| a.contains("sem prancha")),
        "{:?}",
        pl.plano.avisos
    );
    regerar(&mut p, &sem_indice);
    assert!(
        pendencias_m(&p)
            .iter()
            .any(|x| x.campo == "peças" && x.objeto == Some(IdQualquer::de(ids[1])))
    );
    // Um registro por prancha do BALCAO (a digital dele está nas duas) e um do móvel sem prancha.
    assert_eq!(total_no_registro(&p), 3);

    let (mut p, ids) = montar(&[BALCAO_A01]);
    tirar_chapas(&mut p, ids[0]);
    let pl = plano(&p, &sem_indice, &todos());
    assert!(pl.plano.pranchas.is_empty());
    assert!(
        pl.plano.avisos.iter().any(|a| a
            == "1 móvel(is) sem prancha não entraram na conferência do PDF final: ligue o índice."),
        "{:?}",
        pl.plano.avisos
    );
}

/// M5b 1a, teste 5: numa prancha editada à mão, a peça que faz o desenho passar da janela dá "não cabe
/// mais"; a que não aumenta o desenho não dá nada depois de gerar de novo. Nos dois casos a peça deixa o móvel
/// "mudou" (as pranchas não editadas dele têm outra digital); a janela da editada só é medida depois.
#[test]
fn prancha_editada_so_acusa_a_vista_que_passa_da_janela() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let nome_da_vista = "A-01 Armário: externa";

    // Peça que faz a vista passar da janela.
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    let editada = prancha_com_vista(&p, nome_da_vista);
    let nome_editada = p.obter(editada).expect("prancha").nome.clone();
    marcar_prancha_editada(&mut p, editada).expect("marcar");
    // M5b, correções 2, item 1: a peça nova deixa todas as pranchas do móvel para trás, a editada também, e o
    // móvel vira "mudou" (não importa se a prancha é editada). Só depois de gerar de novo a janela da editada
    // é medida: a vista que cresceu não cabe mais nela.
    peca_em(&mut p, ids[0], 4000.0);
    let mud = de_mudanca(&p);
    assert_eq!(mud.len(), 1, "{mud:?}");
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty(), "regerar resolve o mudou");
    let pend = pendencias_m(&p);
    let esperada = format!(
        "A vista \"{nome_da_vista}\" não cabe mais na janela da prancha \"{nome_editada}\", editada à mão: aumente a janela ou apague a prancha e gere o caderno de novo."
    );
    assert!(
        pend.iter().any(|x| x.tipo == TipoDePendencia::VistaNaoCabe
            && x.prancha == nome_editada
            && x.descricao == esperada),
        "{pend:?}"
    );

    // Peça dentro do móvel: o desenho não cresce, e a prancha editada não acusa nada depois de gerar de novo.
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    let editada = prancha_com_vista(&p, nome_da_vista);
    marcar_prancha_editada(&mut p, editada).expect("marcar");
    peca_em(&mut p, ids[0], 0.0);
    assert_eq!(de_mudanca(&p).len(), 1, "a peça muda o móvel");
    regerar(&mut p, &op);
    let pend = pendencias_m(&p);
    assert!(
        !pend.iter().any(|x| x.tipo == TipoDePendencia::VistaNaoCabe),
        "{pend:?}"
    );
    assert!(de_mudanca(&p).is_empty());
}

/// M5b 1a, teste 5 (continuação): a pendência de "não cabe" de uma prancha editada é refeita com a vista de
/// agora: some quando a vista passa a caber e volta quando não cabe.
#[test]
fn prancha_editada_com_nao_cabe_refaz_a_conta_com_a_vista_de_agora() {
    let mut apertado = OpcoesDoCadernoDosMoveis::default();
    apertado.vistas.corte = ConfigDaVista {
        escala: EscalaPedida::Fixa(1),
        folha: FolhaPedida::Automatica,
    };
    let (mut p, _) = montar(&[BALCAO_A01]);
    regerar(&mut p, &apertado);
    let com_nao_cabe = pranchas_do_caderno(&p, TipoDeCaderno::Marcenaria)
        .into_iter()
        .find(|id| {
            p.obter(*id).is_some_and(|pr| {
                pr.carimbo
                    .campos
                    .contains_key(TipoDeCaderno::Marcenaria.campo_nao_cabe())
            })
        })
        .expect("prancha do não cabe");
    let vista_nao_cabe = |p: &Projeto| {
        pendencias_m(p)
            .iter()
            .any(|x| x.tipo == TipoDePendencia::VistaNaoCabe)
    };
    assert!(vista_nao_cabe(&p));

    marcar_prancha_editada(&mut p, com_nao_cabe).expect("marcar");
    assert!(
        vista_nao_cabe(&p),
        "em 1:1 o corte continua sem caber: fica"
    );

    let corte = p
        .vistas()
        .iter()
        .find(|(_, d)| d.nome == "A-01 Armário: corte")
        .map(|(id, _)| id)
        .expect("vista do corte");
    let escala = |p: &mut Projeto, den: u32| {
        p.transacao("escala", |tx| {
            tx.alterar(corte, |d: &mut DefinicaoDeVista| {
                d.escala = EscalaDaVista::nova(den).expect("escala")
            })
        })
        .expect("escala");
    };
    escala(&mut p, 5);
    assert!(!vista_nao_cabe(&p), "em 1:5 o corte passou a caber: some");
    escala(&mut p, 1);
    assert!(vista_nao_cabe(&p), "de volta a 1:1 não cabe: volta");
}

/// M5b, correções 4, item 1 (A1): a prancha editada com "não cabe" gravado acusa cada vista que não cabe de agora, com
/// o nome de agora. Renomear a vista não tira a pendência; apagar a janela, sim.
#[test]
fn nao_cabe_da_prancha_editada_nao_depende_do_nome_da_vista() {
    let mut apertado = OpcoesDoCadernoDosMoveis::default();
    apertado.vistas.corte = ConfigDaVista {
        escala: EscalaPedida::Fixa(1),
        folha: FolhaPedida::Automatica,
    };
    let (mut p, _) = montar(&[BALCAO_A01]);
    regerar(&mut p, &apertado);
    let com_nao_cabe = pranchas_do_caderno(&p, TipoDeCaderno::Marcenaria)
        .into_iter()
        .find(|id| {
            p.obter(*id).is_some_and(|pr| {
                pr.carimbo
                    .campos
                    .contains_key(TipoDeCaderno::Marcenaria.campo_nao_cabe())
            })
        })
        .expect("prancha do não cabe");
    marcar_prancha_editada(&mut p, com_nao_cabe).expect("marcar");
    let nao_cabe = |p: &Projeto| -> Vec<String> {
        pendencias_m(p)
            .into_iter()
            .filter(|x| x.tipo == TipoDePendencia::VistaNaoCabe)
            .map(|x| x.descricao)
            .collect()
    };
    assert_eq!(nao_cabe(&p).len(), 1, "{:?}", nao_cabe(&p));

    let corte = p
        .vistas()
        .iter()
        .find(|(_, d)| d.nome == "A-01 Armário: corte")
        .map(|(id, _)| id)
        .expect("vista do corte");
    p.transacao("renomear a vista", |tx| {
        tx.alterar(corte, |d: &mut DefinicaoDeVista| {
            d.nome = "Corte do armário".to_owned()
        })
    })
    .expect("renomear a vista");
    let pend = nao_cabe(&p);
    assert_eq!(pend.len(), 1, "{pend:?}");
    assert!(pend[0].contains("\"Corte do armário\""), "{pend:?}");

    let desenho = p
        .vista()
        .desenho_da_prancha(com_nao_cabe)
        .map(|(id, _)| id)
        .expect("desenho");
    p.transacao("apagar a janela", |tx| {
        tx.alterar(desenho, |d: &mut modelo::Desenho2D| {
            for f in d.documento.folhas.iter_mut() {
                f.entidades
                    .retain(|e| !matches!(&e.forma, Forma2D::Janela(j) if j.vista == Some(corte)));
            }
        })
    })
    .expect("apagar a janela");
    assert!(nao_cabe(&p).is_empty(), "{:?}", nao_cabe(&p));
}

/// M5b 1a, teste 6: os nomes das pranchas dos móveis são únicos entre todos os móveis do projeto, e o nome
/// de um móvel não muda por causa dos outros.
#[test]
fn nomes_de_prancha_sao_unicos_entre_todos_os_moveis() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let sem_numero = |nome: &'static str, dims| Spec {
        numero: 0,
        nome,
        dims,
        ..BALCAO_A01
    };
    let unicos = |nomes: &[String]| {
        nomes.iter().collect::<std::collections::HashSet<_>>().len() == nomes.len()
    };
    let nomes_do_plano = |pl: &PlanoDoCadernoDosMoveis| -> Vec<String> {
        pl.plano.pranchas.iter().map(|x| x.nome.clone()).collect()
    };

    // Três "Armário" sem número e um "Armário #2" também sem número.
    let (p, _) = montar(&[
        sem_numero("Armário", BALCAO),
        sem_numero("Armário", BALCAO),
        sem_numero("Armário #2", BALCAO),
    ]);
    let nomes = nomes_do_plano(&plano(&p, &op, &todos()));
    assert!(unicos(&nomes), "{nomes:?}");

    // "Armário" com mais folhas (a altura faz a vista passar de uma prancha) e "Armário (2)".
    let (p, _) = montar(&[
        sem_numero("Armário", ALTO),
        sem_numero("Armário (2)", BALCAO),
    ]);
    let nomes = nomes_do_plano(&plano(&p, &op, &todos()));
    assert!(unicos(&nomes), "{nomes:?}");

    // Desmarcar o primeiro não muda o nome do segundo: o que leva " #2" no plano cheio segue com ele
    // quando só ele é marcado.
    let (p, _) = montar(&[sem_numero("Armário", BALCAO), sem_numero("Armário", BALCAO)]);
    let cheia = plano(&p, &op, &todos());
    let na_ordem: Vec<Id<Movel>> = cheia.moveis.iter().map(|m| m.movel).collect();
    let (_, segundo) = (na_ordem[0], na_ordem[1]);
    assert!(pranchas_do_movel_no_plano(&cheia, segundo)[0].ends_with(" #2"));
    let so_o_segundo = SelecaoDeMoveis::Alguns(BTreeSet::from([segundo]));
    let sel = plano(&p, &op, &so_o_segundo);
    assert_eq!(
        pranchas_do_movel_no_plano(&sel, segundo),
        pranchas_do_movel_no_plano(&cheia, segundo)
    );
}

/// M5b 1a, teste 6 (continuação): nome com quebra de linha gera, e o nome da prancha sai sem controle.
#[test]
fn nome_com_quebra_de_linha_gera_e_sai_sem_controle() {
    let (p, _) = montar(&[Spec {
        nome: "Armário\nAlto",
        ..BALCAO_A01
    }]);
    let pl = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    assert!(!pl.plano.pranchas.is_empty());
    assert!(
        pl.plano
            .pranchas
            .iter()
            .all(|x| !x.nome.chars().any(char::is_control)),
    );
    assert!(
        pl.plano
            .pranchas
            .iter()
            .any(|x| x.nome.contains("Armário Alto"))
    );
}

/// M5b 1a: o campo do registro leva até 36 móveis por prancha e cabe em 2.000 caracteres.
#[test]
fn registro_leva_36_moveis_por_prancha_e_cabe_em_2000_caracteres() {
    let specs: Vec<Spec> = (1..=80u32)
        .map(|n| Spec {
            numero: n,
            ..BALCAO_A01
        })
        .collect();
    let (mut p, ids) = montar(&specs);
    for m in &ids {
        tirar_chapas(&mut p, *m);
    }
    regerar(&mut p, &OpcoesDoCadernoDosMoveis::default());
    let r = registros(&p);
    assert_eq!(r.iter().map(|(n, _)| n).sum::<usize>(), 80);
    assert!(r.iter().all(|(n, len)| *n <= 36 && *len <= 2000), "{r:?}");
}

/// Revisão 1 da parte B, item 2: com a externa em folha A4 fixa, a escala automática desce (a altura
/// não cabe a 1:10 nem a 1:25 na A4). O aviso diz a folha fixa, a faixa e a escala nova.
#[test]
fn aviso_de_escala_diz_a_folha_fixa_que_limita() {
    let (p, _) = montar(&[Spec {
        amb: "Cozinha",
        codigo: 1,
        nome: "Torre Alta",
        numero: 1,
        dims: (800.0, 578.0, 3600.0),
    }]);
    let mut op = OpcoesDoCadernoDosMoveis::default();
    op.vistas.externa = ConfigDaVista {
        escala: EscalaPedida::Automatica,
        folha: FolhaPedida::Fixa(folha(SerieDePapel::A4)),
    };
    let pl = plano(&p, &op, &todos());
    let externa = pl
        .plano
        .vistas
        .iter()
        .find(|v| v.definicao.nome.ends_with(": externa"))
        .expect("externa");
    assert_eq!(externa.definicao.escala.denominador(), 50);
    let aviso = pl
        .plano
        .avisos
        .iter()
        .find(|a| a.contains("não cabe, de 1:"))
        .expect("aviso de escala");
    assert!(
        aviso.contains("a vista externa do móvel não cabe, de 1:10 a 1:25, na folha A4"),
        "{aviso}"
    );
    assert!(
        aviso.ends_with(
            "não cabe, de 1:10 a 1:25, na folha A4 paisagem escolhida; a escala do móvel desceu para 1:50."
        ),
        "{aviso}"
    );
    assert!(!aviso.contains("nem a folha"), "{aviso}");
}

/// Item 2: vista em folha A4 fixa que não cabe nem a 1:500 (a menor escala) pede folha maior, com a
/// folha da vista no texto. Sem aviso de descida, que só sai quando a escala desce e serve.
#[test]
fn vista_em_folha_fixa_que_nao_cabe_pede_folha_maior() {
    let (p, _) = montar(&[Spec {
        amb: "Cozinha",
        codigo: 1,
        nome: "Torre Gigante",
        numero: 1,
        dims: (800.0, 578.0, 70000.0),
    }]);
    let mut op = OpcoesDoCadernoDosMoveis::default();
    op.vistas.externa = ConfigDaVista {
        escala: EscalaPedida::Automatica,
        folha: FolhaPedida::Fixa(folha(SerieDePapel::A4)),
    };
    let pl = plano(&p, &op, &todos());
    let pendencia = pl
        .plano
        .pendencias
        .iter()
        .find(|x| x.descricao.contains("nem na menor escala"))
        .expect("pendência da vista que não cabe");
    assert!(
        pendencia.descricao.contains("não cabe na folha A4"),
        "{}",
        pendencia.descricao
    );
    assert!(
        pendencia
            .descricao
            .ends_with("escolhida nem na menor escala; aumente a folha."),
        "{}",
        pendencia.descricao
    );
    assert!(
        !pl.plano
            .avisos
            .iter()
            .any(|a| a.contains("a escala desceu")),
        "{:?}",
        pl.plano.avisos
    );
}

/// Item 2: quadro de peças em A4 fixa que não cabe (1:1) diz para escolher uma folha maior.
#[test]
fn quadro_que_nao_cabe_na_folha_fixa_pede_folha_maior() {
    let (mut p, ids) = montar(&[BALCAO_A01]);
    acrescentar_pecas(&mut p, ids[0], 40);
    let mut op = OpcoesDoCadernoDosMoveis::default();
    op.vistas.quadro_de_pecas = ConfigDaVista {
        escala: EscalaPedida::Automatica,
        folha: FolhaPedida::Fixa(folha(SerieDePapel::A4)),
    };
    let pl = plano(&p, &op, &todos());
    let pendencia = pl
        .plano
        .pendencias
        .iter()
        .find(|x| x.descricao.starts_with("O quadro "))
        .expect("pendência do quadro");
    assert!(
        pendencia.descricao.contains("não cabe na folha A4"),
        "{}",
        pendencia.descricao
    );
    assert!(
        pendencia.descricao.ends_with("; escolha uma folha maior."),
        "{}",
        pendencia.descricao
    );
    assert!(
        !pendencia.descricao.contains("1:1"),
        "{}",
        pendencia.descricao
    );
}

/// Revisão 1 da parte B, item 7: o índice não cria prancha sem tabela. Índice em A1 com 120 móveis sem peças:
/// cada prancha de índice leva a sua tabela, e os 120 vão para o registro, em chaves numeradas de até 36.
#[test]
fn indice_em_a1_com_120_moveis_sem_pecas_nao_cria_prancha_sem_tabela() {
    let specs: Vec<Spec> = (1..=120u32)
        .map(|n| Spec {
            numero: n,
            ..BALCAO_A01
        })
        .collect();
    let (mut p, ids) = montar(&specs);
    for m in &ids {
        tirar_chapas(&mut p, *m);
    }
    let op = OpcoesDoCadernoDosMoveis {
        folhas: vec![folha(SerieDePapel::A1)],
        ..OpcoesDoCadernoDosMoveis::default()
    };
    let pl = plano(&p, &op, &todos());
    assert!(pl.pranchas_de_indice >= 1, "sem índice");
    let mut aplicado = p.clone();
    let res = aplicar_caderno_dos_moveis(&mut aplicado, &pl)
        .expect("aplicar")
        .0;
    for (k, id) in res
        .pranchas_criadas
        .iter()
        .take(pl.pranchas_de_indice)
        .enumerate()
    {
        let tem_tabela = aplicado
            .vista()
            .desenho_da_prancha(*id)
            .is_some_and(|(_, d)| d.documento.folhas.iter().any(|f| !f.entidades.is_empty()));
        assert!(tem_tabela, "prancha de índice {k} sem tabela");
    }
    assert_eq!(total_no_registro(&aplicado), 120);
    assert!(
        registros(&aplicado).iter().all(|(n, _)| *n <= 36),
        "{:?}",
        registros(&aplicado)
    );
}

/// Revisão 1 da parte B, item 7: as chaves do registro dos móveis, com número (`MOVEIS_DO_CADERNO_2`...), são
/// campos internos do caderno, como a primeira; uma chave parecida sem número, ou com outro sufixo, não é.
#[test]
fn chaves_numeradas_do_registro_sao_campos_internos() {
    assert!(cad2d::caderno::e_campo_interno_do_caderno(
        "MOVEIS_DO_CADERNO"
    ));
    assert!(cad2d::caderno::e_campo_interno_do_caderno(
        "MOVEIS_DO_CADERNO_2"
    ));
    assert!(cad2d::caderno::e_campo_interno_do_caderno(
        "MOVEIS_DO_CADERNO_8"
    ));
    assert!(!cad2d::caderno::e_campo_interno_do_caderno(
        "MOVEIS_DO_CADERNO_"
    ));
    assert!(!cad2d::caderno::e_campo_interno_do_caderno(
        "MOVEIS_DO_CADERNO_X"
    ));
    assert!(!cad2d::caderno::e_campo_interno_do_caderno(
        "MOVEIS_DO_CADERNO2"
    ));
    assert!(!cad2d::caderno::e_campo_interno_do_caderno("ESCRITORIO"));
    // M5b, correções 4, item 5: o rótulo da prancha e os antigos são campos do caderno, não da pessoa.
    assert!(cad2d::caderno::e_campo_interno_do_caderno(
        "ROTULO_DO_MOVEL"
    ));
    assert!(cad2d::caderno::e_campo_interno_do_caderno(
        "ROTULO_ANTIGO_DO_MOVEL"
    ));
}

/// M5b, correções 2, item 3: a folha fixa que não coube, lida do carimbo depois de aplicar, diz o que o plano disse.
/// Numa prancha editada à mão, a pendência usa o texto neutro (folha e escala), não o da folha fixa.
#[test]
fn folha_fixa_que_nao_cabe_lida_do_carimbo_e_igual_ao_plano() {
    let (mut p, _) = montar(&[Spec {
        amb: "Cozinha",
        codigo: 1,
        nome: "Torre Gigante",
        numero: 1,
        dims: (800.0, 578.0, 70000.0),
    }]);
    let mut op = OpcoesDoCadernoDosMoveis::default();
    op.vistas.externa = ConfigDaVista {
        escala: EscalaPedida::Automatica,
        folha: FolhaPedida::Fixa(folha(SerieDePapel::A4)),
    };
    let pl = regerar(&mut p, &op);
    let do_plano = pl
        .plano
        .pendencias
        .iter()
        .find(|x| x.descricao.contains("nem na menor escala"))
        .expect("pendência do plano")
        .descricao
        .clone();
    let lida = pendencias_m(&p)
        .into_iter()
        .find(|x| x.tipo == TipoDePendencia::VistaNaoCabe)
        .expect("pendência lida do carimbo");
    assert_eq!(lida.descricao, do_plano);

    // Editada à mão: o texto neutro, com a folha e a escala de agora.
    let id = pranchas_do_caderno(&p, TipoDeCaderno::Marcenaria)
        .into_iter()
        .find(|id| {
            p.obter(*id).is_some_and(|pr| {
                pr.carimbo
                    .campos
                    .contains_key(TipoDeCaderno::Marcenaria.campo_nao_cabe())
            })
        })
        .expect("prancha do não cabe");
    let prancha = p.obter(id).expect("prancha").clone();
    let vista = prancha
        .carimbo
        .campos
        .get(TipoDeCaderno::Marcenaria.campo_nao_cabe())
        .expect("nome da vista")
        .clone();
    let den = p
        .vistas()
        .iter()
        .find(|(_, d)| d.nome == vista)
        .map(|(_, d)| d.escala.denominador())
        .expect("vista");
    marcar_prancha_editada(&mut p, id).expect("marcar");
    let editada = pendencias_m(&p)
        .into_iter()
        .find(|x| x.tipo == TipoDePendencia::VistaNaoCabe)
        .expect("pendência da prancha editada");
    assert_eq!(
        editada.descricao,
        format!(
            "A vista \"{vista}\" não cabe na folha {} a 1:{den}; aumente a folha ou mude a escala.",
            prancha.formato.rotulo()
        )
    );
}

/// M5b, correções 2, item 4: o nome de uma prancha é único também contra o " (n)" de outro móvel que já ganhou
/// " #2". "Armário", "Armário" (com 40 peças: o quadro de peças leva duas pranchas) e "Armário #2 (2)": a terceira
/// ganha " #2" para não repetir a segunda página do segundo.
#[test]
fn nome_com_parenteses_nao_repete_a_folha_de_quem_ganhou_hash_dois() {
    let spec = |nome: &'static str| Spec {
        amb: "Cozinha",
        codigo: 0,
        nome,
        numero: 0,
        dims: BALCAO,
    };
    let (mut p, ids) = montar(&[spec("Armário"), spec("Armário"), spec("Armário #2 (2)")]);
    acrescentar_pecas(&mut p, ids[1], 40);
    let op = OpcoesDoCadernoDosMoveis::default();
    let pl = plano(&p, &op, &todos());
    assert!(
        pranchas_do_movel_no_plano(&pl, ids[1]).len() >= 2,
        "o segundo móvel precisa de duas pranchas: {:?}",
        pranchas_do_movel_no_plano(&pl, ids[1])
    );
    let nomes: BTreeSet<&str> = pl.plano.pranchas.iter().map(|x| x.nome.as_str()).collect();
    assert_eq!(
        nomes.len(),
        pl.plano.pranchas.len(),
        "nomes de prancha repetidos: {:?}",
        pl.plano
            .pranchas
            .iter()
            .map(|x| &x.nome)
            .collect::<Vec<_>>()
    );
}

// M5b, correções 2, item 1: o registro de cada prancha leva a digital de TODAS as pranchas do móvel, e a janela
// de uma prancha editada é medida só quando o móvel está em dia. Cada teste abaixo é um dos casos (a) a (h).

/// As pranchas do caderno dos móveis, pelo nome (a ordem de `pranchas_do_caderno` não é a do plano).
fn nomes_das_pranchas(p: &Projeto) -> BTreeSet<String> {
    pranchas_nomes(p).into_iter().collect()
}

/// Os nomes das pranchas do caderno dos móveis.
fn pranchas_nomes(p: &Projeto) -> Vec<String> {
    pranchas_do_caderno(p, TipoDeCaderno::Marcenaria)
        .into_iter()
        .filter_map(|id| p.obter(id).map(|pr| pr.nome.clone()))
        .collect()
}

/// A prancha do caderno com este nome.
fn prancha_de_nome(p: &Projeto, nome: &str) -> Id<Prancha> {
    pranchas_do_caderno(p, TipoDeCaderno::Marcenaria)
        .into_iter()
        .find(|id| p.obter(*id).is_some_and(|pr| pr.nome == nome))
        .expect("prancha com o nome")
}

/// Apaga uma prancha à mão: o desenho dela sai antes (ele aponta para a prancha).
fn apagar_prancha(p: &mut Projeto, nome: &str) {
    let id = prancha_de_nome(p, nome);
    let desenhos: Vec<Id<modelo::Desenho2D>> = p
        .vista()
        .desenhos()
        .iter()
        .filter(|(_, d)| d.dono == modelo::DonoDesenho::Prancha { prancha: id })
        .map(|(d_id, _)| d_id)
        .collect();
    p.transacao("apagar a prancha", |tx| {
        for d in desenhos {
            tx.remover(d)?;
        }
        tx.remover(id).map(|_| ())
    })
    .expect("apagar a prancha");
}

/// (a) A segunda prancha do móvel (a do quadro) editada à mão: uma peça nova dá "mudou" (a editada não importa), e
/// regerar some com ele. Se o quadro passa da janela da editada, a pendência de "não cabe mais" aparece.
#[test]
fn segunda_prancha_editada_mudou_e_regerar_some_com_ele() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    let quadro = "A-01 Armário (2)";
    assert!(
        nomes_das_pranchas(&p).contains(quadro),
        "{:?}",
        pranchas_nomes(&p)
    );
    let id_quadro = prancha_de_nome(&p, quadro);
    marcar_prancha_editada(&mut p, id_quadro).expect("marcar");

    acrescentar_pecas(&mut p, ids[0], 1);
    let mud = de_mudanca(&p);
    assert_eq!(mud.len(), 1, "{mud:?}");
    assert_eq!(mud[0].objeto, Some(IdQualquer::de(ids[0])));

    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty(), "regerar some o mudou");
    let nao_cabe_mais = pendencias_m(&p)
        .into_iter()
        .filter(|x| x.tipo == TipoDePendencia::VistaNaoCabe && x.prancha == quadro)
        .count();
    assert_eq!(
        nao_cabe_mais, 1,
        "o quadro cresceu e passa da janela da editada"
    );
}

/// (b) Primeira prancha do móvel editada, a segunda não: uma peça nova dá "mudou".
#[test]
fn primeira_prancha_editada_e_segunda_nao_chapa_nova_mudou() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    let primeira = "A-01 Armário";
    let id_primeira = prancha_de_nome(&p, primeira);
    marcar_prancha_editada(&mut p, id_primeira).expect("marcar");

    acrescentar_pecas(&mut p, ids[0], 1);
    let mud = de_mudanca(&p);
    assert_eq!(mud.len(), 1, "{mud:?}");
    assert_eq!(mud[0].objeto, Some(IdQualquer::de(ids[0])));
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty());
}

/// (c) Primeira prancha apagada à mão, a segunda fica: uma peça nova dá "mudou" (o registro da segunda basta).
#[test]
fn primeira_prancha_apagada_a_mao_chapa_nova_mudou() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    apagar_prancha(&mut p, "A-01 Armário");

    acrescentar_pecas(&mut p, ids[0], 1);
    let mud = de_mudanca(&p);
    assert_eq!(mud.len(), 1, "{mud:?}");
    assert_eq!(mud[0].objeto, Some(IdQualquer::de(ids[0])));
}

/// (d, 31 para 32 peças) Com 31 peças o móvel tem 3 pranchas; a 32ª dá "mudou" com o quadro editado, e gerar de novo
/// acrescenta uma prancha (a página nova do quadro). O caso 28 para 29 é `quadro_editado_com_29_pecas...`.
#[test]
fn quadro_editado_com_mais_uma_peca_mudou_e_regerar_cria_pagina_nova() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let n0 = p.chapas_do_movel(ids[0]).count();
    acrescentar_pecas(&mut p, ids[0], (31 - n0) as u32);
    let antes = pranchas_do_movel_no_plano(&regerar(&mut p, &op), ids[0]);
    assert_eq!(antes.len(), 3, "{antes:?}");
    let ultima = antes.last().expect("última prancha").clone();
    let id_ultima = prancha_de_nome(&p, &ultima);
    marcar_prancha_editada(&mut p, id_ultima).expect("marcar");

    acrescentar_pecas(&mut p, ids[0], 1);
    assert_eq!(de_mudanca(&p).len(), 1);
    let depois = pranchas_do_movel_no_plano(&regerar(&mut p, &op), ids[0]);
    assert_eq!(
        depois.len(),
        antes.len() + 1,
        "a página nova do quadro: {depois:?}"
    );
    assert!(de_mudanca(&p).is_empty());
}

/// (e) Vista que sai vazia numa prancha editada: o móvel fica sem peças (o índice tem o registro dele, em dia), e a
/// prancha editada, que ainda mostra as vistas, acusa "ficou vazia".
#[test]
fn vista_que_sai_vazia_numa_editada_ficou_vazia() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    let primeira = "A-01 Armário";
    let id_primeira = prancha_de_nome(&p, primeira);
    marcar_prancha_editada(&mut p, id_primeira).expect("marcar");
    acrescentar_pecas(&mut p, ids[0], 1);
    regerar(&mut p, &op);
    tirar_chapas(&mut p, ids[0]);
    regerar(&mut p, &op);

    let pend = pendencias_m(&p);
    assert!(de_mudanca(&p).is_empty(), "{pend:?}");
    assert!(
        pend.iter().any(|x| x.tipo == TipoDePendencia::VistaNaoCabe
            && x.prancha == primeira
            && x.descricao
                .contains("ficou vazia: apague a janela dela ou a prancha.")),
        "{pend:?}"
    );
}

/// (f) Índice editado, móvel sem peças que ganha peças: "mudou"; regerar resolve.
#[test]
fn indice_editado_movel_sem_pecas_que_ganha_pecas_mudou() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    tirar_chapas(&mut p, ids[0]);
    regerar(&mut p, &op);
    let indice = "Índice dos móveis";
    assert!(
        nomes_das_pranchas(&p).contains(indice),
        "{:?}",
        pranchas_nomes(&p)
    );
    let id_indice = prancha_de_nome(&p, indice);
    marcar_prancha_editada(&mut p, id_indice).expect("marcar");

    acrescentar_pecas(&mut p, ids[0], 1);
    let mud = de_mudanca(&p);
    assert_eq!(mud.len(), 1, "{mud:?}");
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty());
}

/// (g) Prancha editada que cita móvel apagado: o texto da editada; apagar a prancha faz o texto sumir.
#[test]
fn prancha_editada_que_cita_movel_apagado_pede_apagar_a_prancha() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    let primeira = "A-01 Armário";
    let id_primeira = prancha_de_nome(&p, primeira);
    marcar_prancha_editada(&mut p, id_primeira).expect("marcar");
    remover_movel(&mut p, ids[0]);
    regerar(&mut p, &op);

    let texto = format!(
        "A prancha \"{primeira}\", editada à mão, cita um móvel que foi apagado: apague a prancha."
    );
    assert!(
        de_mudanca(&p).iter().any(|x| x.descricao == texto),
        "{:?}",
        de_mudanca(&p)
    );
    apagar_prancha(&mut p, primeira);
    assert!(
        !de_mudanca(&p).iter().any(|x| x.descricao == texto),
        "{:?}",
        de_mudanca(&p)
    );
}

/// (h) Janela da editada aparada em 3 mm com o desenho ainda cabendo; mudar só o nome; regerar: sem pendência.
#[test]
fn janela_aparada_em_3_mm_com_desenho_cabendo_nao_acusa_depois_de_regerar() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let nome_da_vista = "A-01 Armário: externa";
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    let editada = prancha_com_vista(&p, nome_da_vista);
    marcar_prancha_editada(&mut p, editada).expect("marcar");
    let desenho = p
        .vista()
        .desenho_da_prancha(editada)
        .map(|(id, _)| id)
        .expect("desenho");
    let vista_id = p
        .vistas()
        .iter()
        .find(|(_, d)| d.nome == nome_da_vista)
        .map(|(id, _)| id)
        .expect("vista");
    p.transacao("aparar a janela", |tx| {
        tx.alterar(desenho, |d: &mut modelo::Desenho2D| {
            for f in d.documento.folhas.iter_mut() {
                for e in f.entidades.iter_mut() {
                    if let Forma2D::Janela(j) = &mut e.forma
                        && j.vista == Some(vista_id)
                    {
                        j.altura -= 3.0;
                    }
                }
            }
        })
    })
    .expect("aparar");

    muda_nome(&mut p, ids[0]);
    assert_eq!(de_mudanca(&p).len(), 1);
    regerar(&mut p, &op);
    let pend = pendencias_m(&p);
    assert!(de_mudanca(&p).is_empty(), "{pend:?}");
    assert!(
        !pend.iter().any(|x| x.tipo == TipoDePendencia::VistaNaoCabe),
        "{pend:?}"
    );
}

/// M5b, correções 2, item 1 (citação): um móvel sem prancha própria, na segunda página do índice (que está editada),
/// ganha peças e vira "mudou". A pendência cita a primeira página do índice, que não foi editada, e não a editada.
#[test]
fn movel_sem_prancha_na_pagina_editada_do_indice_cita_a_pagina_nao_editada() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let specs: Vec<Spec> = (1..=35u32)
        .map(|n| Spec {
            numero: n,
            ..BALCAO_A01
        })
        .collect();
    let (mut p, ids) = montar(&specs);
    for m in &ids {
        tirar_chapas(&mut p, *m);
    }
    regerar(&mut p, &op);
    let segunda = "Índice dos móveis (2)";
    assert!(
        nomes_das_pranchas(&p).contains(segunda),
        "{:?}",
        pranchas_nomes(&p)
    );
    let id_segunda = prancha_de_nome(&p, segunda);
    marcar_prancha_editada(&mut p, id_segunda).expect("marcar");

    // O último na ordem do caderno (número 35) está na segunda página do índice.
    acrescentar_pecas(&mut p, ids[34], 1);
    let mud = de_mudanca(&p);
    assert_eq!(mud.len(), 1, "{mud:?}");
    assert_eq!(mud[0].prancha, "Índice dos móveis", "{mud:?}");
}

/// Muda o nome do móvel: o rótulo dele (e o das pranchas que ainda não foram geradas de novo) muda com ele.
fn renomear(p: &mut Projeto, m: Id<Movel>, nome: &str) {
    let nome = nome.to_owned();
    p.transacao("renomear", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.nome = nome.clone())
    })
    .expect("renomear");
}

/// Põe o mesmo comprimento em todas as chapas do móvel.
fn comprimento_de_todas(p: &mut Projeto, m: Id<Movel>, comprimento: Medida) {
    let ids: Vec<Id<Chapa>> = p.chapas_do_movel(m).map(|(id, _)| id).collect();
    p.transacao("comprimento", |tx| {
        for id in ids {
            tx.alterar(id, |c: &mut Chapa| c.comprimento = comprimento)?;
        }
        Ok(())
    })
    .expect("comprimento");
}

/// Gera o caderno só com os móveis `ids` (as pranchas não editadas dos outros saem).
fn regerar_so(p: &mut Projeto, op: &OpcoesDoCadernoDosMoveis, ids: &[Id<Movel>]) {
    let sel = SelecaoDeMoveis::Alguns(ids.iter().copied().collect());
    let pl = plano(p, op, &sel);
    aplicar_caderno_dos_moveis(p, &pl).expect("aplicar");
}

/// M5b, correções 3, item 1 (teste 1): "Armário" gerado, prancha 1 editada, renomeado para "Estante" e gerado de
/// novo; de volta a "Armário" a prancha não editada tem a digital de "Estante", então o móvel "mudou" (mesmo que a
/// editada tenha a digital de agora). Gerar de novo tira. O mesmo com a medida da chapa.
#[test]
fn volta_ao_nome_antigo_com_prancha_nao_editada_com_outro_nome_muda() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    let id_marcada = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, id_marcada).expect("marcar");

    renomear(&mut p, ids[0], "Estante");
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty(), "{:?}", de_mudanca(&p));
    renomear(&mut p, ids[0], "Armário");
    let mud = de_mudanca(&p);
    assert_eq!(mud.len(), 1, "{mud:?}");
    assert_eq!(mud[0].objeto, Some(IdQualquer::de(ids[0])));
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty(), "{:?}", de_mudanca(&p));

    // A medida: 2400 mm, 1200 mm e de volta ao que estava. A prancha não editada leva a de agora; a editada, a antiga.
    let antes = p
        .chapas_do_movel(ids[0])
        .next()
        .map(|(_, c)| c.comprimento)
        .expect("chapa");
    comprimento_de_todas(&mut p, ids[0], mm(2400.0));
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty(), "{:?}", de_mudanca(&p));
    comprimento_de_todas(&mut p, ids[0], mm(1200.0));
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty(), "{:?}", de_mudanca(&p));
    comprimento_de_todas(&mut p, ids[0], antes);
    let mud = de_mudanca(&p);
    assert_eq!(
        mud.len(),
        1,
        "a medida voltou, mas a não editada tem 1200: {mud:?}"
    );
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty(), "{:?}", de_mudanca(&p));
}

/// M5b, correções 3, item 6 (refeito o teste (d)): o quadro de peças cabe em 28 linhas numa página. Com 28 peças o
/// quadro editado mostra a página 1; a 29ª peça faz a página 2 nascer ("peças 2"): o móvel "mudou", e gerar de novo
/// cria a vista e tira o "mudou".
#[test]
fn quadro_editado_com_29_pecas_mudou_e_regerar_cria_pecas_2() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let n0 = p.chapas_do_movel(ids[0]).count();
    acrescentar_pecas(&mut p, ids[0], (28 - n0) as u32);
    regerar(&mut p, &op);
    assert!(
        !p.vistas()
            .iter()
            .any(|(_, d)| d.nome == "A-01 Armário: peças 2")
    );
    let quadro = prancha_com_vista(&p, "A-01 Armário: peças");
    marcar_prancha_editada(&mut p, quadro).expect("marcar");

    acrescentar_pecas(&mut p, ids[0], 1);
    let mud = de_mudanca(&p);
    assert_eq!(mud.len(), 1, "{mud:?}");
    assert_eq!(mud[0].objeto, Some(IdQualquer::de(ids[0])));

    regerar(&mut p, &op);
    assert!(
        p.vistas()
            .iter()
            .any(|(_, d)| d.nome == "A-01 Armário: peças 2"),
        "a página 2 do quadro"
    );
    assert!(de_mudanca(&p).is_empty(), "{:?}", de_mudanca(&p));
}

/// M5b, correções 3, item 2: com o quadro de peças desligado, a 29ª peça deixa a página 2 fora do caderno. A
/// conferência (c) acusa "não mostra peças 2" e pede o tipo de vista ligado; gerar com ele ligado resolve.
#[test]
fn quadro_desligado_sem_pecas_2_acusa_e_ligar_resolve() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let n0 = p.chapas_do_movel(ids[0]).count();
    acrescentar_pecas(&mut p, ids[0], (28 - n0) as u32);
    regerar(&mut p, &op);
    let quadro = prancha_com_vista(&p, "A-01 Armário: peças");
    marcar_prancha_editada(&mut p, quadro).expect("marcar");

    acrescentar_pecas(&mut p, ids[0], 1);
    let mut sem_quadro = op.clone();
    sem_quadro.incluir_quadro_de_pecas = false;
    regerar(&mut p, &sem_quadro);
    let texto = "O caderno não mostra peças 2 do móvel A-01 Armário; gere o caderno de novo com esse tipo de vista ligado.";
    assert!(
        de_mudanca(&p).iter().any(|x| x.descricao == texto),
        "{:?}",
        de_mudanca(&p)
    );
    // O móvel está em dia: a vista que falta não deixa o índice velho.
    assert!(
        cad2d::caderno::quadros_velhos(&p).is_empty(),
        "{:?}",
        cad2d::caderno::quadros_velhos(&p)
    );

    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty(), "{:?}", de_mudanca(&p));
}

/// M5b, correções 3, item 3: móvel desmarcado com a prancha editada dele. A digital dele não bate com registro
/// nenhum, e o texto manda gerar "com ele marcado". Gerar com ele marcado resolve.
#[test]
fn movel_desmarcado_com_prancha_editada_pede_marcado() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            numero: 2,
            nome: "Torre",
            ..BALCAO_A01
        },
    ]);
    regerar(&mut p, &op);
    let id_marcada = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, id_marcada).expect("marcar");
    acrescentar_pecas(&mut p, ids[0], 1);

    regerar_so(&mut p, &op, &[ids[1]]);
    let texto = "O móvel A-01 Armário mudou depois de gerar o caderno dos móveis; gere o caderno de novo com ele marcado.";
    assert!(
        de_mudanca(&p).iter().any(|x| x.descricao == texto),
        "{:?}",
        de_mudanca(&p)
    );

    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty(), "{:?}", de_mudanca(&p));
}

/// M5b, correções 3, item 3 (continuação): móvel que perdeu as peças, com o índice desligado. Sem peças, ele só tem
/// registro na prancha editada, e o texto manda gerar "com ele marcado e o índice ligado". Ligar o índice resolve.
#[test]
fn movel_que_perdeu_as_pecas_com_indice_desligado_pede_indice_ligado() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    let id_marcada = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, id_marcada).expect("marcar");
    tirar_chapas(&mut p, ids[0]);

    let mut sem_indice = op.clone();
    sem_indice.incluir_indice = false;
    regerar(&mut p, &sem_indice);
    let texto = "O móvel A-01 Armário mudou depois de gerar o caderno dos móveis; gere o caderno de novo com ele marcado e o índice ligado.";
    assert!(
        de_mudanca(&p).iter().any(|x| x.descricao == texto),
        "{:?}",
        de_mudanca(&p)
    );

    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty(), "{:?}", de_mudanca(&p));
}

/// M5b, correções 3, item 4 (a): com o índice desligado, o móvel sem prancha (Y) vai ao registro da primeira prancha.
/// Se essa prancha é editada e tem a janela de outro móvel (X), Y apagado só aparece no registro dela: nenhuma
/// pendência.
#[test]
fn movel_apagado_citado_so_no_registro_da_editada_nao_pende() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            numero: 2,
            nome: "Torre",
            ..BALCAO_A01
        },
    ]);
    tirar_chapas(&mut p, ids[1]);
    let mut sem_indice = op.clone();
    sem_indice.incluir_indice = false;
    regerar(&mut p, &sem_indice);
    let id_marcada = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, id_marcada).expect("marcar");
    remover_movel(&mut p, ids[1]);
    regerar(&mut p, &sem_indice);

    assert!(pendencias_m(&p).is_empty(), "{:?}", pendencias_m(&p));
}

/// M5b, correções 3, item 4 (c): índice editado que cita um móvel apagado: "gere de novo". Gerar de novo cria um
/// índice não editado com os outros móveis sem prancha, e então não há mais nada a pedir.
#[test]
fn indice_editado_com_movel_apagado_pede_gerar_de_novo_e_depois_nada() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            numero: 2,
            nome: "Estante",
            ..BALCAO_A01
        },
    ]);
    tirar_chapas(&mut p, ids[0]);
    tirar_chapas(&mut p, ids[1]);
    regerar(&mut p, &op);
    let id_marcada = prancha_de_nome(&p, "Índice dos móveis");
    marcar_prancha_editada(&mut p, id_marcada).expect("marcar");
    remover_movel(&mut p, ids[0]);

    let texto = "Um móvel do caderno foi apagado; gere o caderno dos móveis de novo com o índice ligado, ou apague a prancha \"Índice dos móveis\".";
    assert!(
        de_mudanca(&p).iter().any(|x| x.descricao == texto),
        "{:?}",
        de_mudanca(&p)
    );
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty(), "{:?}", de_mudanca(&p));
}

/// M5b, correções 4, item 3: o índice editado que cita um móvel apagado pede o índice ligado (ou apagar a prancha).
/// Gerar com o índice desligado mantém a pendência; ligado tira; apagar a prancha também tira.
#[test]
fn indice_editado_com_movel_apagado_pede_indice_ligado_ou_apagar_a_prancha() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let texto = "Um móvel do caderno foi apagado; gere o caderno dos móveis de novo com o índice ligado, ou apague a prancha \"Índice dos móveis\".";
    let preparo = || {
        let (mut p, ids) = montar(&[
            BALCAO_A01,
            Spec {
                numero: 2,
                nome: "Estante",
                ..BALCAO_A01
            },
        ]);
        tirar_chapas(&mut p, ids[0]);
        tirar_chapas(&mut p, ids[1]);
        regerar(&mut p, &op);
        let id_marcada = prancha_de_nome(&p, "Índice dos móveis");
        marcar_prancha_editada(&mut p, id_marcada).expect("marcar");
        remover_movel(&mut p, ids[0]);
        p
    };
    let tem_texto = |p: &Projeto| de_mudanca(p).iter().any(|x| x.descricao == texto);

    let mut p = preparo();
    let mut sem_indice = op.clone();
    sem_indice.incluir_indice = false;
    regerar(&mut p, &sem_indice);
    assert!(tem_texto(&p), "{:?}", de_mudanca(&p));
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty(), "{:?}", de_mudanca(&p));

    let mut p = preparo();
    apagar_prancha(&mut p, "Índice dos móveis");
    assert!(!tem_texto(&p), "{:?}", de_mudanca(&p));
    assert!(de_mudanca(&p).is_empty(), "{:?}", de_mudanca(&p));
}

/// M5b, correções 3, item 5: prancha editada com "não cabe" gravado. Sem peças, a vista de corte fica vazia: a
/// prancha acusa só "ficou vazia", nunca "não cabe". Apagar a janela da vista tira a pendência da prancha.
#[test]
fn vista_vazia_com_nao_cabe_gravado_so_ficou_vazia_e_apagar_a_janela_tira() {
    let mut apertado = OpcoesDoCadernoDosMoveis::default();
    apertado.vistas.corte = ConfigDaVista {
        escala: EscalaPedida::Fixa(1),
        folha: FolhaPedida::Automatica,
    };
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &apertado);
    let com_nao_cabe = pranchas_do_caderno(&p, TipoDeCaderno::Marcenaria)
        .into_iter()
        .find(|id| {
            p.obter(*id).is_some_and(|pr| {
                pr.carimbo
                    .campos
                    .contains_key(TipoDeCaderno::Marcenaria.campo_nao_cabe())
            })
        })
        .expect("prancha do não cabe");
    let nome = p.obter(com_nao_cabe).expect("prancha").nome.clone();
    marcar_prancha_editada(&mut p, com_nao_cabe).expect("marcar");

    tirar_chapas(&mut p, ids[0]);
    regerar(&mut p, &apertado);
    let pend = pendencias_m(&p);
    let ficou = format!(
        "A vista \"A-01 Armário: corte\" da prancha \"{nome}\", editada à mão, ficou vazia: apague a janela dela ou a prancha."
    );
    assert!(pend.iter().any(|x| x.descricao == ficou), "{pend:?}");
    assert!(
        !pend
            .iter()
            .any(|x| x.tipo == TipoDePendencia::VistaNaoCabe && x.descricao.contains("não cabe")),
        "{pend:?}"
    );

    let vista_corte = p
        .vistas()
        .iter()
        .find(|(_, d)| d.nome == "A-01 Armário: corte")
        .map(|(id, _)| id)
        .expect("vista do corte");
    let desenho = p
        .vista()
        .desenho_da_prancha(com_nao_cabe)
        .map(|(id, _)| id)
        .expect("desenho");
    p.transacao("apagar a janela", |tx| {
        tx.alterar(desenho, |d: &mut modelo::Desenho2D| {
            for f in d.documento.folhas.iter_mut() {
                f.entidades.retain(
                    |e| !matches!(&e.forma, Forma2D::Janela(j) if j.vista == Some(vista_corte)),
                );
            }
        })
    })
    .expect("apagar a janela");
    let pend = pendencias_m(&p);
    assert!(
        !pend
            .iter()
            .any(|x| x.tipo == TipoDePendencia::VistaNaoCabe && x.prancha == nome),
        "{pend:?}"
    );
}

/// Um móvel em L para as correções 4, item 2: dois trechos (o A, o do balcão, e o B, com um canto).
fn movel_em_l(p: &mut Projeto, m: Id<Movel>) {
    let mut receita = receita_de_um_trecho(p);
    let mut segundo = receita.trechos[0].clone();
    segundo.interior = Vao {
        no: 101,
        conteudo: Conteudo::Livre(Vec::new()),
    };
    receita.trechos.push(segundo);
    receita.cantos = vec![Canto {
        virada: Lado::Esquerda,
        passa: Passa::Primeiro,
        tipo: TipoDeCanto::Cego,
        regua: Medida::ZERO,
    }];
    receita.proximo_no = 200;
    p.transacao("receita em L", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.receita = Some(receita))
    })
    .expect("receita em L");
}

/// Uma peça do trecho B (a chave dele) no móvel em L.
fn peca_no_trecho_b(p: &mut Projeto, m: Id<Movel>) {
    let mat = material(p);
    let mut peca = chapa(
        m,
        mat,
        Papel::Divisoria,
        300.0,
        500.0,
        Transformacao::translacao(900.0, 0.0, 0.0),
    );
    peca.origem = Origem::Gerada {
        chave: Chave::no_trecho(1, 101, Papel::Divisoria, 0),
    };
    inserir(p, peca);
    numerar_chapas(p, m);
}

/// Tira de todas as pranchas do caderno a janela da vista de este nome, como um desenho apagado à mão.
fn tirar_janela(p: &mut Projeto, nome: &str) {
    let vista = p
        .vistas()
        .iter()
        .find(|(_, d)| d.nome == nome)
        .map(|(id, _)| id)
        .expect("vista");
    let desenhos: Vec<Id<modelo::Desenho2D>> = p
        .vista()
        .desenhos()
        .iter()
        .filter(|(_, d)| matches!(d.dono, modelo::DonoDesenho::Prancha { .. }))
        .map(|(id, _)| id)
        .collect();
    p.transacao("tirar a janela", |tx| {
        for d in desenhos {
            tx.alterar(d, |des: &mut modelo::Desenho2D| {
                for f in des.documento.folhas.iter_mut() {
                    f.entidades.retain(
                        |e| !matches!(&e.forma, Forma2D::Janela(j) if j.vista == Some(vista)),
                    );
                }
            })?;
        }
        Ok(())
    })
    .expect("tirar a janela");
}

/// M5b, correções 4, item 2 (M1): a prancha editada mostra "interna A"; todas as peças saem e o caderno é gerado de
/// novo com o índice. A "interna B" não tem desenho, então não falta no caderno: a pendência é só "ficou vazia".
#[test]
fn falta_pagina_nao_acusa_vista_vazia() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    movel_em_l(&mut p, ids[0]);
    regerar(&mut p, &op);
    let id = prancha_com_vista(&p, "A-01 Armário: interna A");
    marcar_prancha_editada(&mut p, id).expect("marcar");

    tirar_chapas(&mut p, ids[0]);
    regerar(&mut p, &op);
    let pend = pendencias_m(&p);
    assert!(
        pend.iter()
            .any(|x| x.descricao.contains("interna A") && x.descricao.contains("ficou vazia")),
        "{pend:?}"
    );
    assert!(
        !pend.iter().any(|x| x.descricao.contains("não mostra")),
        "{pend:?}"
    );
}

/// M5b, correções 4, item 2 (M1), a outra metade: a "interna B" tem peças e não está no caderno (a janela saiu), então
/// falta; o caderno pede o tipo de vista ligado.
#[test]
fn falta_pagina_acusa_vista_com_pecas_que_o_caderno_nao_mostra() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    movel_em_l(&mut p, ids[0]);
    regerar(&mut p, &op);
    let id = prancha_com_vista(&p, "A-01 Armário: interna A");
    marcar_prancha_editada(&mut p, id).expect("marcar");
    // A peça nova muda o móvel; a geração seguinte põe a "interna B" no caderno, e a janela dela sai à mão. A editada
    // da "interna A" fica para trás, com a digital de antes: é nela que a conferência mede as vistas que faltam.
    peca_no_trecho_b(&mut p, ids[0]);
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty(), "{:?}", de_mudanca(&p));
    tirar_janela(&mut p, "A-01 Armário: interna B");

    let pend = pendencias_m(&p);
    let texto = "O caderno não mostra interna B do móvel A-01 Armário; gere o caderno de novo com esse tipo de vista ligado.";
    assert!(pend.iter().any(|x| x.descricao == texto), "{pend:?}");
}

/// M5b, correções 4, item 4 (B1): uma prancha editada sem vista (as janelas apagadas) não faz o rótulo do móvel ganhar
/// " #2": o texto de "mudou" diz "A-01 Armário", só.
#[test]
fn prancha_editada_sem_janela_nao_poe_hash_dois_no_rotulo() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    let id = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, id).expect("marcar");
    let desenho = p
        .vista()
        .desenho_da_prancha(id)
        .map(|(id, _)| id)
        .expect("desenho");
    p.transacao("apagar as janelas", |tx| {
        tx.alterar(desenho, |d: &mut modelo::Desenho2D| {
            for f in d.documento.folhas.iter_mut() {
                f.entidades
                    .retain(|e| !matches!(&e.forma, Forma2D::Janela(_)));
            }
        })
    })
    .expect("apagar as janelas");

    acrescentar_pecas(&mut p, ids[0], 1);
    let mud = de_mudanca(&p);
    assert_eq!(mud.len(), 1, "{mud:?}");
    assert_eq!(
        mud[0].descricao,
        "O móvel A-01 Armário mudou depois de gerar o caderno dos móveis; gere o caderno de novo com ele marcado."
    );
}

/// Troca os números de dois móveis numa transação só.
fn trocar_numeros(p: &mut Projeto, a: Id<Movel>, b: Id<Movel>) {
    let na = p.obter(a).expect("móvel a").numero;
    let nb = p.obter(b).expect("móvel b").numero;
    p.transacao("trocar números", |tx| {
        tx.alterar(a, |m: &mut Movel| m.numero = nb)?;
        tx.alterar(b, |m: &mut Movel| m.numero = na)
    })
    .expect("trocar números");
}

/// Renomeia a vista de este nome (o título que a pessoa escreve).
fn renomear_vista(p: &mut Projeto, nome: &str, novo: &str) {
    let id = p
        .vistas()
        .iter()
        .find(|(_, d)| d.nome == nome)
        .map(|(id, _)| id)
        .expect("vista");
    let novo = novo.to_owned();
    p.transacao("renomear a vista", |tx| {
        tx.alterar(id, |d: &mut DefinicaoDeVista| d.nome = novo.clone())
    })
    .expect("renomear a vista");
}

/// O móvel de uma vista de marcenaria, pelo nome dela.
fn movel_da_vista(p: &Projeto, nome: &str) -> Id<Movel> {
    p.vistas()
        .iter()
        .find_map(|(_, d)| match d.tipo {
            modelo::TipoDaVista::DetalheDeMarcenaria { movel, .. } if d.nome == nome => Some(movel),
            _ => None,
        })
        .expect("móvel da vista")
}

/// Os nomes das vistas que a prancha mostra.
fn nomes_das_vistas_da_prancha(p: &Projeto, id: Id<Prancha>) -> Vec<String> {
    let Some((_, d)) = p.vista().desenho_da_prancha(id) else {
        return Vec::new();
    };
    d.documento
        .folhas
        .iter()
        .flat_map(|f| f.entidades.iter())
        .filter_map(|e| match &e.forma {
            Forma2D::Janela(j) => j.vista.and_then(|v| p.obter(v)).map(|def| def.nome.clone()),
            _ => None,
        })
        .collect()
}

/// Gera e aplica o caderno dos móveis (todos), e devolve o registro para o desfazer.
fn regerar_com_registro(p: &mut Projeto, op: &OpcoesDoCadernoDosMoveis) -> modelo::Registro {
    let pl = plano(p, op, &todos());
    aplicar_caderno_dos_moveis(p, &pl).expect("aplicar").1
}

/// Texto da pendência de prancha editada que cita o nome antigo do móvel.
fn cita_o_antigo(prancha: &str, velho: &str, hoje: &str) -> String {
    format!(
        "A prancha \"{prancha}\", editada à mão, cita o nome antigo do móvel ({velho}; hoje é {hoje}): gere o caderno de novo; se continuar, corrija o nome da prancha ou o título da vista."
    )
}

/// M5b, correções 5b, item 1: o título que cita só o número velho ("A-01: vista frontal") pede correção quando o móvel
/// vira A-02; gerar de novo mantém a pendência; corrigir o título a tira.
#[test]
fn titulo_so_com_o_numero_velho_pede_correcao_ate_ser_corrigido() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            numero: 2,
            nome: "Torre",
            ..BALCAO_A01
        },
    ]);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, arm).expect("marcar");
    renomear_vista(&mut p, "A-01 Armário: externa", "A-01: vista frontal");

    trocar_numeros(&mut p, ids[0], ids[1]);
    regerar(&mut p, &op);
    let cita = cita_o_antigo("A-02 Armário", "A-01 Armário", "A-02 Armário");
    assert!(
        pendencias_m(&p).iter().any(|x| x.descricao == cita),
        "{:?}",
        pendencias_m(&p)
    );
    assert!(
        nomes_das_vistas_da_prancha(&p, arm).contains(&"A-01: vista frontal".to_owned()),
        "o título escrito fica"
    );
    regerar(&mut p, &op);
    assert!(
        pendencias_m(&p).iter().any(|x| x.descricao == cita),
        "{:?}",
        pendencias_m(&p)
    );

    renomear_vista(&mut p, "A-01: vista frontal", "Vista frontal");
    assert!(
        !pendencias_m(&p).iter().any(|x| x.descricao == cita),
        "{:?}",
        pendencias_m(&p)
    );
}

/// M5b, correções 5b, item 2: o título "A-01 X: " com 180 letras, depois de o móvel ganhar um nome de 60 letras, passaria
/// dos 200 caracteres. Não troca (a prancha, de nome curto, troca), a pendência aparece e gerar dá certo.
#[test]
fn nome_trocado_que_passa_de_200_caracteres_nao_troca_e_a_pendencia_avisa() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[Spec {
        nome: "X",
        ..BALCAO_A01
    }]);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 X");
    marcar_prancha_editada(&mut p, arm).expect("marcar");
    let letras = "a".repeat(180);
    renomear_vista(&mut p, "A-01 X: externa", &format!("A-01 X: {letras}"));

    let nome_novo = "N".repeat(60);
    renomear(&mut p, ids[0], &nome_novo);
    regerar(&mut p, &op);

    let rotulo_novo = format!("A-01 {nome_novo}");
    assert_eq!(p.obter(arm).expect("prancha").nome, rotulo_novo);
    assert!(
        nomes_das_vistas_da_prancha(&p, arm)
            .iter()
            .all(|n| n == &format!("A-01 X: {letras}")),
        "{:?}",
        nomes_das_vistas_da_prancha(&p, arm)
    );
    let cita = cita_o_antigo(&rotulo_novo, "A-01 X", &rotulo_novo);
    assert!(
        pendencias_m(&p).iter().any(|x| x.descricao == cita),
        "{:?}",
        pendencias_m(&p)
    );
}

/// M5b, correções 5b, item 3: a troca de rótulo leva também o nome do desenho da prancha e o da vista (como
/// `renomear_prancha` e `renomear_vista`).
#[test]
fn troca_de_rotulo_leva_o_nome_do_desenho_da_prancha_e_da_vista() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            numero: 2,
            nome: "Torre",
            ..BALCAO_A01
        },
    ]);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, arm).expect("marcar");
    let vista = p
        .vistas()
        .iter()
        .find(|(_, d)| d.nome == "A-01 Armário: externa")
        .map(|(id, _)| id)
        .expect("vista externa");
    p.transacao("desenho livre da vista", |tx| {
        tx.garantir_desenho_da_vista(vista).map(|_| ())
    })
    .expect("desenho da vista");

    trocar_numeros(&mut p, ids[0], ids[1]);
    regerar(&mut p, &op);

    assert_eq!(p.obter(arm).expect("prancha").nome, "A-02 Armário");
    let (_, d_prancha) = p
        .vista()
        .desenho_da_prancha(arm)
        .expect("desenho da prancha");
    assert_eq!(d_prancha.nome, "A-02 Armário");
    let (_, d_vista) = p.vista().desenho_da_vista(vista).expect("desenho da vista");
    assert_eq!(d_vista.nome, "A-02 Armário: externa");
    assert_eq!(p.obter(vista).expect("vista").nome, "A-02 Armário: externa");
}

/// M5b, correções 4, item 5 (teste i): A-01 Armário e A-02 Torre, as duas com a prancha 1 editada, trocam de número.
/// Antes de gerar, "mudou"; depois, as editadas levam os nomes e os títulos novos, sem pendência; um desfazer volta tudo.
#[test]
fn editadas_acompanham_a_troca_de_numero_e_um_desfazer_volta_tudo() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            numero: 2,
            nome: "Torre",
            ..BALCAO_A01
        },
    ]);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 Armário");
    let torre = prancha_de_nome(&p, "A-02 Torre");
    marcar_prancha_editada(&mut p, arm).expect("marcar");
    marcar_prancha_editada(&mut p, torre).expect("marcar");

    trocar_numeros(&mut p, ids[0], ids[1]);
    let antes: BTreeSet<IdQualquer> = de_mudanca(&p).iter().filter_map(|x| x.objeto).collect();
    assert!(
        antes.contains(&IdQualquer::de(ids[0])) && antes.contains(&IdQualquer::de(ids[1])),
        "{:?}",
        de_mudanca(&p)
    );

    let registro = regerar_com_registro(&mut p, &op);
    assert_eq!(p.obter(arm).expect("prancha").nome, "A-02 Armário");
    assert_eq!(p.obter(torre).expect("prancha").nome, "A-01 Torre");
    assert!(
        nomes_das_vistas_da_prancha(&p, arm)
            .iter()
            .all(|n| n.starts_with("A-02 Armário: ")),
        "{:?}",
        nomes_das_vistas_da_prancha(&p, arm)
    );
    assert!(
        nomes_das_vistas_da_prancha(&p, torre)
            .iter()
            .all(|n| n.starts_with("A-01 Torre: ")),
        "{:?}",
        nomes_das_vistas_da_prancha(&p, torre)
    );
    assert!(pendencias_m(&p).is_empty(), "{:?}", pendencias_m(&p));

    let mut historico = Historico::novo(100);
    historico.registrar(registro);
    historico.desfazer(&mut p).expect("desfazer");
    assert_eq!(p.obter(arm).expect("prancha").nome, "A-01 Armário");
    assert_eq!(p.obter(torre).expect("prancha").nome, "A-02 Torre");
    assert!(
        nomes_das_vistas_da_prancha(&p, arm)
            .iter()
            .all(|n| n.starts_with("A-01 Armário: ")),
        "{:?}",
        nomes_das_vistas_da_prancha(&p, arm)
    );
}

/// M5b, correções 4, item 5 (teste ii): a pessoa retitulou a vista para "Vista do A-01 Armário". Depois da troca de
/// número, o título fica e a prancha pede a correção (b); gerar outra vez mantém; corrigir o título tira.
#[test]
fn titulo_que_ainda_cita_o_rotulo_velho_pede_correcao_ate_ser_corrigido() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            numero: 2,
            nome: "Torre",
            ..BALCAO_A01
        },
    ]);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, arm).expect("marcar");
    renomear_vista(&mut p, "A-01 Armário: externa", "Vista do A-01 Armário");

    trocar_numeros(&mut p, ids[0], ids[1]);
    regerar(&mut p, &op);
    let cita = cita_o_antigo("A-02 Armário", "A-01 Armário", "A-02 Armário");
    assert!(
        pendencias_m(&p).iter().any(|x| x.descricao == cita),
        "{:?}",
        pendencias_m(&p)
    );
    assert!(
        nomes_das_vistas_da_prancha(&p, arm).contains(&"Vista do A-01 Armário".to_owned()),
        "o título escrito fica"
    );
    regerar(&mut p, &op);
    assert!(
        pendencias_m(&p).iter().any(|x| x.descricao == cita),
        "{:?}",
        pendencias_m(&p)
    );

    renomear_vista(&mut p, "Vista do A-01 Armário", "Externa do armário");
    assert!(
        !pendencias_m(&p).iter().any(|x| x.descricao == cita),
        "{:?}",
        pendencias_m(&p)
    );
}

/// M5b, correções 4, item 5 (teste iii): o título "Corte do armário", escrito pela pessoa, fica e não pende nada.
#[test]
fn titulo_novo_sem_o_rotulo_velho_fica_sem_pendencia() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            numero: 2,
            nome: "Torre",
            ..BALCAO_A01
        },
    ]);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, arm).expect("marcar");
    renomear_vista(&mut p, "A-01 Armário: externa", "Corte do armário");

    trocar_numeros(&mut p, ids[0], ids[1]);
    regerar(&mut p, &op);
    assert!(
        nomes_das_vistas_da_prancha(&p, arm).contains(&"Corte do armário".to_owned()),
        "{:?}",
        nomes_das_vistas_da_prancha(&p, arm)
    );
    assert!(pendencias_m(&p).is_empty(), "{:?}", pendencias_m(&p));
}

/// M5b, correções 4, item 5 (teste iv): um rótulo novo que contém o velho ("A-01 Armário alto") não é citação do velho;
/// um título que escreve o velho solto ("Vista do A-01 Armário") é.
#[test]
fn rotulo_novo_que_contem_o_velho_nao_cita_e_o_velho_solto_cita() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, arm).expect("marcar");

    renomear(&mut p, ids[0], "Armário alto");
    regerar(&mut p, &op);
    assert_eq!(p.obter(arm).expect("prancha").nome, "A-01 Armário alto");
    assert!(
        nomes_das_vistas_da_prancha(&p, arm)
            .iter()
            .all(|n| n.starts_with("A-01 Armário alto: ")),
        "{:?}",
        nomes_das_vistas_da_prancha(&p, arm)
    );
    assert!(pendencias_m(&p).is_empty(), "{:?}", pendencias_m(&p));

    // O título que cita o velho solto, escrito antes da troca de nome: a troca o deixa, e a pendência (b) aparece.
    let (mut p2, ids2) = montar(&[BALCAO_A01]);
    regerar(&mut p2, &op);
    let arm2 = prancha_de_nome(&p2, "A-01 Armário");
    marcar_prancha_editada(&mut p2, arm2).expect("marcar");
    renomear_vista(&mut p2, "A-01 Armário: externa", "Vista do A-01 Armário");
    renomear(&mut p2, ids2[0], "Armário alto");
    regerar(&mut p2, &op);
    let cita = cita_o_antigo("A-01 Armário alto", "A-01 Armário", "A-01 Armário alto");
    assert!(
        pendencias_m(&p2).iter().any(|x| x.descricao == cita),
        "{:?}",
        pendencias_m(&p2)
    );
    assert!(
        nomes_das_vistas_da_prancha(&p2, arm2).contains(&"Vista do A-01 Armário".to_owned()),
        "o título escrito fica"
    );
}

/// M5b, correções 4, item 5 (teste v): dois "A DEFINIR Armário" (o segundo é "#2"). Renomeia-se o primeiro: o segundo
/// perde o " #2" e a digital das pranchas dele não muda. Ele fica "mudou" (só pelo rótulo) e gerar de novo tira.
#[test]
fn so_o_hash_dois_muda_e_o_outro_fica_mudou_ate_gerar() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        Spec {
            numero: 0,
            nome: "Armário",
            ..BALCAO_A01
        },
        Spec {
            numero: 0,
            nome: "Armário",
            ..BALCAO_A01
        },
    ]);
    regerar(&mut p, &op);
    let base = movel_da_vista(&p, "A DEFINIR Armário: externa");
    let outro = *ids.iter().find(|i| **i != base).expect("o outro");
    let segundo = prancha_de_nome(&p, "A DEFINIR Armário #2");
    assert!(
        nomes_das_vistas_da_prancha(&p, segundo)
            .iter()
            .all(|n| n.starts_with("A DEFINIR Armário #2: ")),
        "{:?}",
        pranchas_nomes(&p)
    );

    renomear(&mut p, base, "Estante");
    let mud = de_mudanca(&p);
    let texto = "O móvel A DEFINIR Armário mudou depois de gerar o caderno dos móveis; gere o caderno de novo com ele marcado.";
    assert!(
        mud.iter()
            .any(|x| x.objeto == Some(IdQualquer::de(outro)) && x.descricao == texto),
        "{mud:?}"
    );
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty(), "{:?}", de_mudanca(&p));
    assert!(pranchas_nomes(&p).contains(&"A DEFINIR Armário".to_owned()));
}

/// M5b, correções 4, item 5 (teste vi): a editada de móvel desmarcado também é retitulada (o móvel existe).
#[test]
fn editada_de_movel_desmarcado_e_retitulada_mesmo_assim() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            numero: 2,
            nome: "Torre",
            ..BALCAO_A01
        },
    ]);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, arm).expect("marcar");

    trocar_numeros(&mut p, ids[0], ids[1]);
    regerar_so(&mut p, &op, &[ids[1]]);
    assert_eq!(p.obter(arm).expect("prancha").nome, "A-02 Armário");
}

/// M5b, correções 3, item 7: o aviso das "Folhas" do índice sai pela geração inteira. Com A4 em pé (a coluna do índice
/// encolhe), o móvel X tem 9 pranchas. Duas pranchas editadas de outros móveis, com números dentro da numeração de X,
/// partem a lista dele em trechos ("M-01 a M-03, M-05...") e ela passa da coluna. Com uma só, a lista ainda cabe.
#[test]
fn folhas_do_indice_que_nao_cabem_avisam_na_geracao_inteira() {
    fn com_vaos(vaos: usize) -> PlanoDoCadernoDosMoveis {
        let so_externa = OpcoesDoCadernoDosMoveis {
            incluir_quadro_de_pecas: false,
            incluir_quadro_de_ferragens: false,
            incluir_interna: false,
            incluir_corte: false,
            incluir_indice: false,
            ..OpcoesDoCadernoDosMoveis::default()
        };
        let specs: Vec<Spec> = (1..=10u32)
            .map(|n| Spec {
                numero: n,
                nome: "Zeta",
                ..BALCAO_A01
            })
            .collect();
        let (mut p, _) = montar(&specs);
        regerar(&mut p, &so_externa);
        // As pranchas com os números 2, 4, 6 e 8 viram editadas: ficam no caderno com o número que tinham.
        let alvo = [2u32, 4, 6, 8];
        for id in pranchas_do_caderno(&p, TipoDeCaderno::Marcenaria) {
            let numero = p.obter(id).expect("prancha").numero;
            if alvo[..vaos].contains(&numero) {
                marcar_prancha_editada(&mut p, id).expect("marcar");
            }
        }
        let x = inserir_moveis(
            &mut p,
            &[Spec {
                amb: "Sala",
                codigo: 2,
                numero: 20,
                nome: "Xis",
                ..BALCAO_A01
            }],
        );
        acrescentar_pecas(&mut p, x[0], 140);
        let opcoes = OpcoesDoCadernoDosMoveis {
            folhas: vec![FormatoDaPrancha::Normalizado {
                serie: SerieDePapel::A4,
                orientacao: Orientacao::Retrato,
            }],
            ..OpcoesDoCadernoDosMoveis::default()
        };
        plano(
            &p,
            &opcoes,
            &SelecaoDeMoveis::Alguns(x.iter().copied().collect()),
        )
    }

    let com_dois = com_vaos(2);
    let aviso = "Índice: as folhas do móvel B-20 Xis não couberam na coluna.";
    assert!(
        com_dois.plano.avisos.iter().any(|a| a == aviso),
        "{:?}",
        com_dois.plano.avisos
    );
    let com_um = com_vaos(1);
    assert!(
        !com_um
            .plano
            .avisos
            .iter()
            .any(|a| a.contains("não couberam na coluna")),
        "{:?}",
        com_um.plano.avisos
    );
}

/// Põe `n` ferragens no móvel, com comprimentos nominais de `inicio` a `inicio + n - 1` mm: cada uma é uma linha do
/// quadro de ferragens (o quadro agrupa por item e comprimento).
fn acrescentar_ferragens(p: &mut Projeto, m: Id<Movel>, inicio: u32, n: u32) {
    let item = inserir(
        p,
        ItemFerragem {
            forma: Default::default(),
            nome: "Puxador".into(),
            codigo: "PUX".into(),
            revisao: 1,
            tipo: "puxador".into(),
            unidade: "un".into(),
            pecas_por_unidade: 1,
            codigos_externos: Default::default(),
            regra: RegraFuracao::puxador(),
            conferido_em: None,
        },
    );
    p.transacao("ferragens", |tx| {
        for i in 0..n {
            tx.inserir(FerragemAplicada {
                movel: m,
                item,
                origem: Origem::Manual,
                chapas: Vec::new(),
                posicao: Medida::ZERO,
                afastamento: None,
                comprimento_nominal: Some(mm(f64::from(inicio + i))),
                etiquetas: Vec::new(),
            });
        }
        Ok(())
    })
    .expect("ferragens");
}

/// M5b, correções 3, item 2 (ferragens): o quadro de ferragens cabe em 28 linhas numa página. A 29ª linha faz a página
/// 2 ("ferragens 2") nascer. Com o quadro de ferragens desligado, a conferência (c) acusa "não mostra ferragens 2";
/// ligado de novo, gerar resolve.
#[test]
fn quadro_de_ferragens_desligado_sem_ferragens_2_acusa_e_ligar_resolve() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    acrescentar_ferragens(&mut p, ids[0], 100, 28);
    regerar(&mut p, &op);
    assert!(
        !p.vistas()
            .iter()
            .any(|(_, d)| d.nome == "A-01 Armário: ferragens 2")
    );
    let quadro = prancha_com_vista(&p, "A-01 Armário: ferragens");
    marcar_prancha_editada(&mut p, quadro).expect("marcar");

    acrescentar_ferragens(&mut p, ids[0], 200, 1);
    assert_eq!(de_mudanca(&p).len(), 1, "{:?}", de_mudanca(&p));
    let mut sem_quadro = op.clone();
    sem_quadro.incluir_quadro_de_ferragens = false;
    regerar(&mut p, &sem_quadro);
    let texto = "O caderno não mostra ferragens 2 do móvel A-01 Armário; gere o caderno de novo com esse tipo de vista ligado.";
    assert!(
        de_mudanca(&p).iter().any(|x| x.descricao == texto),
        "{:?}",
        de_mudanca(&p)
    );

    regerar(&mut p, &op);
    assert!(
        p.vistas()
            .iter()
            .any(|(_, d)| d.nome == "A-01 Armário: ferragens 2")
    );
    assert!(de_mudanca(&p).is_empty(), "{:?}", de_mudanca(&p));
}

/// Põe na prancha `nome_da_prancha` uma janela da vista `nome_da_vista` (que está noutra prancha), como quem cola a
/// vista de outro móvel na folha.
fn por_janela_da_vista(p: &mut Projeto, nome_da_prancha: &str, nome_da_vista: &str) {
    let destino = prancha_de_nome(p, nome_da_prancha);
    let id_vista = p
        .vistas()
        .iter()
        .find(|(_, d)| d.nome == nome_da_vista)
        .map(|(id, _)| id)
        .expect("vista");
    let mut forma = None;
    for id in pranchas_do_caderno(p, TipoDeCaderno::Marcenaria) {
        let Some((_, d)) = p.vista().desenho_da_prancha(id) else {
            continue;
        };
        for f in &d.documento.folhas {
            for e in &f.entidades {
                if forma.is_none()
                    && matches!(&e.forma, Forma2D::Janela(j) if j.vista == Some(id_vista))
                {
                    forma = Some(e.forma.clone());
                }
            }
        }
    }
    let forma = forma.expect("janela da vista");
    let id_desenho = p
        .vista()
        .desenhos()
        .iter()
        .find(|(_, d)| matches!(d.dono, modelo::DonoDesenho::Prancha { prancha } if prancha == destino))
        .map(|(id, _)| id)
        .expect("desenho da prancha");
    p.transacao("pôr a janela", |tx| {
        tx.alterar(id_desenho, |des: &mut modelo::Desenho2D| {
            des.documento.folhas[0]
                .entidades
                .push(Entidade2D::nova(forma.clone()));
        })
    })
    .expect("pôr a janela");
}

/// Apaga a prancha de este id (e o desenho dela), pelo id e não pelo nome: depois de gerar pode haver outra com o mesmo
/// nome (a editada que ficou e a nova do plano).
fn apagar_prancha_de_id(p: &mut Projeto, id: Id<Prancha>) {
    let desenhos: Vec<Id<modelo::Desenho2D>> = p
        .vista()
        .desenhos()
        .iter()
        .filter(|(_, d)| d.dono == modelo::DonoDesenho::Prancha { prancha: id })
        .map(|(d_id, _)| d_id)
        .collect();
    p.transacao("apagar a prancha", |tx| {
        for d in desenhos {
            tx.remover(d)?;
        }
        tx.remover(id).map(|_| ())
    })
    .expect("apagar a prancha");
}

/// M5b, correções 5a, item 1 (D3): o dono da prancha é o primeiro móvel do registro. Apagado o dono (A-01 Armário, com
/// peças), a prancha editada não tem dono: não retitula, não pende rótulo, e não vira "A-03 Prateleira", o segundo do
/// registro.
#[test]
fn dono_apagado_deixa_a_prancha_sem_dono_e_nao_vira_o_segundo_do_registro() {
    let op = OpcoesDoCadernoDosMoveis {
        incluir_indice: false,
        ..OpcoesDoCadernoDosMoveis::default()
    };
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            numero: 3,
            nome: "Prateleira",
            ..BALCAO_A01
        },
    ]);
    tirar_chapas(&mut p, ids[1]);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, arm).expect("marcar");

    remover_movel(&mut p, ids[0]);
    regerar(&mut p, &op);

    let antigos: Vec<String> = pendencias_m(&p)
        .iter()
        .map(|x| x.descricao.clone())
        .filter(|d| d.contains("nome antigo"))
        .collect();
    assert!(antigos.is_empty(), "{antigos:?}");
    assert_eq!(p.obter(arm).expect("prancha").nome, "A-01 Armário");
    // Sem dono, a editada não leva linha de rótulo para o Prateleira, o segundo do registro.
    let gravado = p
        .obter(arm)
        .expect("prancha")
        .carimbo
        .campos
        .get("ROTULO_DO_MOVEL")
        .cloned()
        .unwrap_or_default();
    assert!(!gravado.contains(&ids[1].to_string()), "{gravado}");
}

/// M5b, correções 5a, item 2 (teste i, D1): a prancha editada do Armário mostra uma janela da Torre. Quando a Torre
/// troca de número, a janela acompanha o nome novo, sem pendência; troca de novo, e acompanha de novo.
#[test]
fn janela_de_outro_movel_na_editada_acompanha_o_rotulo_dele() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            numero: 2,
            nome: "Torre",
            ..BALCAO_A01
        },
    ]);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, arm).expect("marcar");
    por_janela_da_vista(&mut p, "A-01 Armário", "A-02 Torre: externa");

    ajustar_numero(&mut p, ids[1], 5);
    assert!(
        de_mudanca(&p)
            .iter()
            .any(|x| x.objeto == Some(IdQualquer::de(ids[1]))),
        "{:?}",
        de_mudanca(&p)
    );
    regerar(&mut p, &op);
    assert!(
        nomes_das_vistas_da_prancha(&p, arm).contains(&"A-05 Torre: externa".to_owned()),
        "{:?}",
        nomes_das_vistas_da_prancha(&p, arm)
    );
    assert!(pendencias_m(&p).is_empty(), "{:?}", pendencias_m(&p));

    ajustar_numero(&mut p, ids[1], 6);
    regerar(&mut p, &op);
    assert!(
        nomes_das_vistas_da_prancha(&p, arm).contains(&"A-06 Torre: externa".to_owned()),
        "{:?}",
        nomes_das_vistas_da_prancha(&p, arm)
    );
    assert!(pendencias_m(&p).is_empty(), "{:?}", pendencias_m(&p));
}

/// M5b, correções 5a, item 2 (teste ii): a mesma vista da Torre em duas pranchas editadas (a da Torre e a do Armário)
/// muda uma vez só, e as duas ficam certas, sem pendência.
#[test]
fn mesma_vista_em_duas_editadas_muda_uma_vez_e_fica_certa_nas_duas() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            numero: 2,
            nome: "Torre",
            ..BALCAO_A01
        },
    ]);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 Armário");
    let torre = prancha_de_nome(&p, "A-02 Torre");
    marcar_prancha_editada(&mut p, arm).expect("marcar");
    marcar_prancha_editada(&mut p, torre).expect("marcar");
    por_janela_da_vista(&mut p, "A-01 Armário", "A-02 Torre: externa");

    ajustar_numero(&mut p, ids[1], 5);
    regerar(&mut p, &op);
    let certo = "A-05 Torre: externa".to_owned();
    assert!(
        nomes_das_vistas_da_prancha(&p, arm).contains(&certo),
        "{:?}",
        nomes_das_vistas_da_prancha(&p, arm)
    );
    assert!(
        nomes_das_vistas_da_prancha(&p, torre).contains(&certo),
        "{:?}",
        nomes_das_vistas_da_prancha(&p, torre)
    );
    assert_eq!(p.obter(torre).expect("prancha").nome, "A-05 Torre");
    assert!(pendencias_m(&p).is_empty(), "{:?}", pendencias_m(&p));
}

/// M5b, correções 5a, item 2 (teste iii): o Armário vai de A-01 a A-05 e volta a A-01, com a pessoa ter escrito
/// "Vista do A-01 Armário". Enquanto o número é outro, a pendência (b) cita o antigo; de volta, não há pendência e o
/// rótulo antigo sai da prancha.
#[test]
fn ida_e_volta_do_numero_nao_deixa_pendencia_nem_linha_antiga() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            numero: 2,
            nome: "Torre",
            ..BALCAO_A01
        },
    ]);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, arm).expect("marcar");
    renomear_vista(&mut p, "A-01 Armário: externa", "Vista do A-01 Armário");

    ajustar_numero(&mut p, ids[0], 5);
    regerar(&mut p, &op);
    let cita = cita_o_antigo("A-05 Armário", "A-01 Armário", "A-05 Armário");
    assert!(
        pendencias_m(&p).iter().any(|x| x.descricao == cita),
        "{:?}",
        pendencias_m(&p)
    );

    ajustar_numero(&mut p, ids[0], 1);
    regerar(&mut p, &op);
    assert_eq!(p.obter(arm).expect("prancha").nome, "A-01 Armário");
    assert!(pendencias_m(&p).is_empty(), "{:?}", pendencias_m(&p));
    assert!(
        !p.obter(arm)
            .expect("prancha")
            .carimbo
            .campos
            .contains_key("ROTULO_ANTIGO_DO_MOVEL"),
        "a linha antiga devia sair"
    );
}

/// M5b, correções 5a, item 3: a Torre some com a janela dela na prancha editada do Armário. A pendência "cita um móvel
/// que foi apagado" continua depois de gerar, uma por prancha, e some ao apagar a prancha.
#[test]
fn janela_de_movel_apagado_em_editada_alheia_segue_pendente_ate_apagar_a_prancha() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            numero: 2,
            nome: "Torre",
            ..BALCAO_A01
        },
    ]);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, arm).expect("marcar");
    por_janela_da_vista(&mut p, "A-01 Armário", "A-02 Torre: externa");

    remover_movel(&mut p, ids[1]);
    regerar(&mut p, &op);
    // M5b, correções 6, item 4: o dono (o Armário) existe, então o aviso manda apagar a janela, não a prancha.
    let texto = "A prancha \"A-01 Armário\", editada à mão, mostra um móvel que foi apagado: apague a janela dele.";
    let achados = pendencias_m(&p)
        .iter()
        .filter(|x| x.descricao == texto)
        .count();
    assert_eq!(achados, 1, "{:?}", pendencias_m(&p));
    apagar_prancha_de_id(&mut p, arm);
    assert!(
        !pendencias_m(&p).iter().any(|x| x.descricao == texto),
        "{:?}",
        pendencias_m(&p)
    );
}

/// M5b, correções 6, item 1 (prancha): o sufixo "(suíte)" entra uma vez. Gerar de novo, sem corrigir o título que
/// ainda cita o nome velho, não o repete; corrigido o título, também não.
#[test]
fn sufixo_da_prancha_nao_cresce_nas_geracoes() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, arm).expect("marcar");
    renomear_vista(&mut p, "A-01 Armário: externa", "Vista do A-01 Armário");
    renomear(&mut p, ids[0], "Armário (suíte)");

    regerar(&mut p, &op);
    assert_eq!(p.obter(arm).expect("prancha").nome, "A-01 Armário (suíte)");
    regerar(&mut p, &op);
    assert_eq!(p.obter(arm).expect("prancha").nome, "A-01 Armário (suíte)");
    let cita = cita_o_antigo(
        "A-01 Armário (suíte)",
        "A-01 Armário",
        "A-01 Armário (suíte)",
    );
    assert!(
        pendencias_m(&p).iter().any(|x| x.descricao == cita),
        "{:?}",
        pendencias_m(&p)
    );

    renomear_vista(&mut p, "Vista do A-01 Armário", "Externa do armário");
    regerar(&mut p, &op);
    assert_eq!(p.obter(arm).expect("prancha").nome, "A-01 Armário (suíte)");
    assert!(pendencias_m(&p).is_empty(), "{:?}", pendencias_m(&p));
}

/// M5b, correções 6, item 1 (vista): com outra vista da prancha ainda citando o nome velho, o título "A-01 Armário:
/// suíte: interna" não ganha ": suíte" de novo na geração seguinte.
#[test]
fn sufixo_do_titulo_da_vista_nao_cresce_nas_geracoes() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[BALCAO_A01]);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, arm).expect("marcar");
    por_janela_da_vista(&mut p, "A-01 Armário", "A-01 Armário: interna");
    renomear_vista(&mut p, "A-01 Armário: externa", "Vista do A-01 Armário");
    renomear(&mut p, ids[0], "Armário: suíte");

    regerar(&mut p, &op);
    assert!(
        nomes_das_vistas_da_prancha(&p, arm).contains(&"A-01 Armário: suíte: interna".to_owned()),
        "{:?}",
        nomes_das_vistas_da_prancha(&p, arm)
    );
    regerar(&mut p, &op);
    let nomes = nomes_das_vistas_da_prancha(&p, arm);
    assert!(
        nomes.contains(&"A-01 Armário: suíte: interna".to_owned()),
        "{nomes:?}"
    );
    assert!(
        nomes.iter().all(|n| !n.contains("suíte: suíte")),
        "{nomes:?}"
    );
}

/// M5b, correções 6, item 2: uma prancha editada com janelas de 40 móveis de nome longo. O `ROTULO_DO_MOVEL` leva só as
/// linhas que cabem no teto do campo (`modelo::MAX_CARACTERES_DO_CAMPO`), com o dono primeiro; gerar dá certo.
#[test]
fn rotulo_da_editada_com_40_moveis_de_nome_longo_cabe_no_campo_e_o_dono_fica() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let specs: Vec<Spec> = (1..=41u32)
        .map(|n| Spec {
            numero: n,
            ..BALCAO_A01
        })
        .collect();
    let (mut p, ids) = montar(&specs);
    regerar(&mut p, &op);
    let arm = prancha_de_nome(&p, "A-01 Armário");
    marcar_prancha_editada(&mut p, arm).expect("marcar");
    for n in 2..=41u32 {
        por_janela_da_vista(
            &mut p,
            "A-01 Armário",
            &format!("A-{n:02} Armário: externa"),
        );
    }
    for (i, id) in ids.iter().enumerate() {
        renomear(
            &mut p,
            *id,
            &format!("Armário {:02} {}", i + 1, "x".repeat(150)),
        );
    }
    regerar(&mut p, &op);

    let campo = p
        .obter(arm)
        .expect("prancha")
        .carimbo
        .campos
        .get("ROTULO_DO_MOVEL")
        .cloned()
        .expect("campo do rótulo");
    assert!(
        campo.chars().count() <= modelo::MAX_CARACTERES_DO_CAMPO,
        "{} caracteres",
        campo.chars().count()
    );
    assert!(campo.starts_with(&format!("{}=", ids[0])), "{campo}");
}

/// M5b, correções 6, item 3: a vista de marcenaria colada no índice editado (prancha sem dono) troca de título quando o
/// móvel muda de número; o nome da prancha de índice fica.
#[test]
fn indice_editado_com_janela_colada_troca_o_titulo_da_vista() {
    let op = OpcoesDoCadernoDosMoveis::default();
    let (mut p, ids) = montar(&[
        BALCAO_A01,
        Spec {
            numero: 2,
            nome: "Torre",
            ..BALCAO_A01
        },
    ]);
    regerar(&mut p, &op);
    let indice = prancha_de_nome(&p, "Índice dos móveis");
    marcar_prancha_editada(&mut p, indice).expect("marcar");
    por_janela_da_vista(&mut p, "Índice dos móveis", "A-02 Torre: externa");

    ajustar_numero(&mut p, ids[1], 5);
    regerar(&mut p, &op);
    assert!(
        nomes_das_vistas_da_prancha(&p, indice).contains(&"A-05 Torre: externa".to_owned()),
        "{:?}",
        nomes_das_vistas_da_prancha(&p, indice)
    );
    assert_eq!(p.obter(indice).expect("prancha").nome, "Índice dos móveis");
    assert!(pendencias_m(&p).is_empty(), "{:?}", pendencias_m(&p));
}

// ---------------------------------------------------------------------------------------
// Ficha de cada peça (D8, M7b)
// ---------------------------------------------------------------------------------------

/// Um furo de 5 mm, 11 mm de profundidade, na face principal da chapa (x, y em mm).
fn furar(p: &mut Projeto, chapa: Id<Chapa>, x: f64, y: f64) {
    p.transacao("furo da ficha", |tx| {
        tx.alterar(chapa, |c: &mut Chapa| {
            c.usinagens.push(Usinagem::Furo {
                face: Face::Principal,
                x: mm(x),
                y: mm(y),
                diametro: mm(5.0),
                profundidade: mm(11.0),
                passante: false,
                escareado: false,
                origem: OrigemUsinagem::Manual,
            })
        })
    })
    .expect("furo");
}

/// Um furo de `diametro` mm, 11 mm de profundidade, na face principal da chapa (x, y em mm).
fn furar_de_diametro(p: &mut Projeto, chapa: Id<Chapa>, x: f64, y: f64, diametro: f64) {
    p.transacao("furo da ficha", |tx| {
        tx.alterar(chapa, |c: &mut Chapa| {
            c.usinagens.push(Usinagem::Furo {
                face: Face::Principal,
                x: mm(x),
                y: mm(y),
                diametro: mm(diametro),
                profundidade: mm(11.0),
                passante: false,
                escareado: false,
                origem: OrigemUsinagem::Manual,
            })
        })
    })
    .expect("furo");
}

/// A chapa do móvel com o número `n`.
fn chapa_com_numero(p: &Projeto, m: Id<Movel>, n: u32) -> Id<Chapa> {
    p.chapas_do_movel(m)
        .find(|(_, c)| c.numero == n)
        .map(|(id, _)| id)
        .expect("chapa com o número")
}

/// As opções com a ficha de peça ligada e as escalas automáticas.
fn com_ficha() -> OpcoesDoCadernoDosMoveis {
    OpcoesDoCadernoDosMoveis {
        incluir_ficha_de_peca: true,
        ..Default::default()
    }
}

/// As fichas do plano: (nome, denominador, folha da prancha) de cada vista de ficha, na ordem do plano.
fn fichas_do_plano(pl: &PlanoDoCadernoDosMoveis) -> Vec<(String, u32, FormatoDaPrancha)> {
    let mut saida = Vec::new();
    for pr in &pl.plano.pranchas {
        for i in &pr.vistas_indices {
            let v = &pl.plano.vistas[*i];
            if v.definicao.nome.contains("ficha da peça") {
                saida.push((
                    v.definicao.nome.clone(),
                    v.definicao.escala.denominador(),
                    pr.formato,
                ));
            }
        }
    }
    saida
}

/// A cópia do projeto com o número de cada chapa tirado (como num arquivo que nunca numerou as peças).
fn chapas_sem_numero(p: &Projeto) -> Projeto {
    fn tirar(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(mapa) => {
                if mapa.contains_key("usinagens") && mapa.contains_key("fitas") {
                    mapa.remove("numero");
                }
                for x in mapa.values_mut() {
                    tirar(x);
                }
            }
            serde_json::Value::Array(itens) => {
                for x in itens {
                    tirar(x);
                }
            }
            _ => {}
        }
    }
    let mut v = serde_json::to_value(p).expect("json do projeto");
    tirar(&mut v);
    serde_json::from_value(v).expect("projeto sem números")
}

/// Os nomes das vistas de cada plano que não são de ficha, com o denominador de cada uma.
fn escalas_sem_ficha(pl: &PlanoDoCadernoDosMoveis) -> Vec<(String, u32)> {
    pl.plano
        .vistas
        .iter()
        .filter(|v| !v.definicao.nome.contains("ficha da peça"))
        .map(|v| (v.definicao.nome.clone(), v.definicao.escala.denominador()))
        .collect()
}

#[test]
fn ficha_desligada_por_padrao_nao_cria_ficha() {
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let c1 = chapa_com_numero(&p, ids[0], 1);
    furar(&mut p, c1, 100.0, 100.0);
    let padrao = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    let explicito = plano(
        &p,
        &OpcoesDoCadernoDosMoveis {
            incluir_ficha_de_peca: false,
            ..Default::default()
        },
        &todos(),
    );
    assert_eq!(nomes_das_vistas(&padrao), nomes_das_vistas(&explicito));
    assert_eq!(escalas(&padrao), escalas(&explicito));
    assert!(
        nomes_das_vistas(&padrao)
            .iter()
            .all(|n| !n.contains("ficha")),
        "{:?}",
        nomes_das_vistas(&padrao)
    );
}

#[test]
fn ficha_ligada_uma_por_chapa_com_usinagem_na_ordem_depois_dos_quadros() {
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let c5 = chapa_com_numero(&p, ids[0], 5);
    furar(&mut p, c5, 50.0, 50.0);
    let c2 = chapa_com_numero(&p, ids[0], 2);
    furar(&mut p, c2, 50.0, 50.0);
    let pl = plano(&p, &com_ficha(), &todos());
    let nomes = nomes_das_vistas(&pl);
    let fichas: Vec<&String> = nomes
        .iter()
        .filter(|n| n.contains("ficha da peça"))
        .collect();
    assert_eq!(fichas.len(), 2, "{nomes:?}");
    assert!(
        fichas[0].ends_with(": ficha da peça 2") && fichas[1].ends_with(": ficha da peça 5"),
        "{nomes:?}"
    );
    let primeira = nomes
        .iter()
        .position(|n| n.contains("ficha da peça"))
        .expect("ficha");
    let ultimo_quadro = nomes
        .iter()
        .rposition(|n| {
            n.ends_with(": peças") || n.contains(": peças ") || n.contains(": ferragens")
        })
        .expect("quadro");
    assert!(ultimo_quadro < primeira, "{nomes:?}");
}

#[test]
fn ficha_escala_cinco_quando_cabe_em_a3() {
    // Peça extra de 500 x 300 com um furo, que cabe com folga a 1:5 em A3. A peça 1 do balcão não serve: a
    // ordem das chapas muda de um processo para outro, e a Porta (820 de altura) não cabe a 1:5 em A3.
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let grande = peca_extra(
        &mut p,
        ids[0],
        Papel::Divisoria,
        (0.0, 0.0, 0.0),
        (500.0, 300.0, 18.0),
    );
    furar(&mut p, grande, 100.0, 100.0);
    let pl = plano(&p, &com_ficha(), &todos());
    let fichas = fichas_do_plano(&pl);
    assert_eq!(fichas.len(), 1, "{fichas:?}");
    assert_eq!(fichas[0].1, 5, "{fichas:?}");
    assert_eq!(fichas[0].2, a3(), "{fichas:?}");
}

#[test]
fn ficha_escala_dez_quando_so_cabe_assim() {
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let grande = peca_extra(
        &mut p,
        ids[0],
        Papel::Divisoria,
        (0.0, 0.0, 0.0),
        (1500.0, 900.0, 18.0),
    );
    furar(&mut p, grande, 100.0, 100.0);
    let numero = p.obter(grande).expect("peça").numero;
    let pl = plano(&p, &com_ficha(), &todos());
    let fichas = fichas_do_plano(&pl);
    let da_grande = fichas
        .iter()
        .find(|(n, _, _)| n.ends_with(&format!("ficha da peça {numero}")))
        .expect("ficha da peça grande");
    assert_eq!(da_grande.1, 10, "{fichas:?}");
}

#[test]
fn ficha_nao_muda_a_escala_das_outras_vistas_do_movel() {
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let c1 = chapa_com_numero(&p, ids[0], 1);
    // Vinte e quatro tipos de furo na mesma chapa: a legenda fica alta, e a ficha pede folha maior que a do móvel
    // (A2 a 1:5, com o móvel a 1:10 em A3). Se ela entrasse nas escolhas automáticas, o móvel desceria de escala.
    for k in 0..24 {
        furar_de_diametro(&mut p, c1, 40.0 + k as f64 * 25.0, 40.0, 3.0 + k as f64);
    }
    let sem = plano(&p, &OpcoesDoCadernoDosMoveis::default(), &todos());
    let com = plano(&p, &com_ficha(), &todos());
    assert_eq!(escalas_sem_ficha(&sem), escalas_sem_ficha(&com));
}

#[test]
fn ficha_com_escala_e_folha_fixas_usa_as_fixas() {
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let c1 = chapa_com_numero(&p, ids[0], 1);
    furar(&mut p, c1, 100.0, 100.0);
    let mut op = com_ficha();
    op.vistas.ficha_de_peca = ConfigDaVista {
        escala: EscalaPedida::Fixa(20),
        folha: FolhaPedida::Fixa(a3()),
    };
    let pl = plano(&p, &op, &todos());
    let fichas = fichas_do_plano(&pl);
    assert_eq!(fichas.len(), 1, "{fichas:?}");
    assert_eq!(fichas[0].1, 20);
    assert_eq!(fichas[0].2, a3());
}

#[test]
fn ficha_que_nao_cabe_de_1_5_a_1_10_avisa_e_desce_a_escala() {
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let grande = peca_extra(
        &mut p,
        ids[0],
        Papel::Divisoria,
        (0.0, 0.0, 0.0),
        (2750.0, 1840.0, 18.0),
    );
    furar(&mut p, grande, 100.0, 100.0);
    let numero = p.obter(grande).expect("peça").numero;
    let mut op = com_ficha();
    op.vistas.ficha_de_peca.folha = FolhaPedida::Fixa(FormatoDaPrancha::Normalizado {
        serie: SerieDePapel::A4,
        orientacao: Orientacao::Paisagem,
    });
    let pl = plano(&p, &op, &todos());
    // Na A4 a ficha só cabe a 1:50: a 1:20 e a 1:25 ficam fora da folha com o cabeçalho e as cotas.
    let aviso = format!(
        "a ficha da peça {numero} não cabe de 1:5 a 1:10 na folha A4 paisagem; a escala dela desceu para 1:50."
    );
    assert!(
        pl.plano.avisos.iter().any(|a| a.ends_with(&aviso)),
        "{:?}",
        pl.plano.avisos
    );
    let fichas = fichas_do_plano(&pl);
    let da_peca = fichas
        .iter()
        .find(|(n, _, _)| n.ends_with(&format!("ficha da peça {numero}")))
        .expect("ficha da peça grande");
    assert_eq!(da_peca.1, 50, "{fichas:?}");
    assert_eq!(
        da_peca.2,
        FormatoDaPrancha::Normalizado {
            serie: SerieDePapel::A4,
            orientacao: Orientacao::Paisagem,
        },
        "{fichas:?}"
    );
}

#[test]
fn fichas_de_pecas_sem_numero_tem_nomes_unicos() {
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let c1 = chapa_com_numero(&p, ids[0], 1);
    furar(&mut p, c1, 100.0, 100.0);
    let c2 = chapa_com_numero(&p, ids[0], 2);
    furar(&mut p, c2, 100.0, 100.0);
    let p = chapas_sem_numero(&p);
    let pl = plano(&p, &com_ficha(), &todos());
    let nomes = nomes_das_vistas(&pl);
    let fichas: Vec<&String> = nomes
        .iter()
        .filter(|n| n.contains("ficha da peça"))
        .collect();
    assert_eq!(fichas.len(), 2, "{nomes:?}");
    assert!(
        fichas[0].ends_with(": ficha da peça sem número")
            && fichas[1].ends_with(": ficha da peça sem número 2"),
        "{nomes:?}"
    );
}

#[test]
fn ficha_no_arquivo_antigo_e_invalido_volta_ao_padrao_e_ida_e_volta() {
    let dir = std::env::temp_dir().join(format!("axiordos-ficha-m7b-{}", std::process::id()));
    let caminho = caminho_das_opcoes_dos_moveis(&dir);

    // Arquivo antigo: sem os campos da ficha, ela fica desligada e sem aviso.
    std::fs::create_dir_all(caminho.parent().expect("pasta")).expect("pasta");
    std::fs::write(&caminho, r#"{"incluir_corte": false}"#).expect("escrever");
    let antigo = carregar_opcoes_dos_moveis(&caminho).expect("carregar antigo");
    assert!(!antigo.incluir_ficha_de_peca);
    assert_eq!(antigo.vistas.ficha_de_peca, ConfigDaVista::default());
    assert!(
        antigo.avisos_de_carga.is_empty(),
        "{:?}",
        antigo.avisos_de_carga
    );

    // Campos inválidos: voltam ao padrão, cada um com aviso.
    std::fs::write(
        &caminho,
        r#"{"incluir_ficha_de_peca": "sim", "vistas": {"ficha_de_peca": 5}}"#,
    )
    .expect("escrever");
    let ruim = carregar_opcoes_dos_moveis(&caminho).expect("carregar ruim");
    assert!(!ruim.incluir_ficha_de_peca);
    assert_eq!(ruim.vistas.ficha_de_peca, ConfigDaVista::default());
    assert_eq!(ruim.avisos_de_carga.len(), 2, "{:?}", ruim.avisos_de_carga);

    // Ida e volta com a ficha configurada.
    let mut o = com_ficha();
    o.vistas.ficha_de_peca = ConfigDaVista {
        escala: EscalaPedida::Fixa(20),
        folha: FolhaPedida::Fixa(a3()),
    };
    salvar_opcoes_dos_moveis(&caminho, &o).expect("salvar");
    let volta = carregar_opcoes_dos_moveis(&caminho).expect("carregar volta");
    assert_eq!(volta, o);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ficha_aplicar_e_regerar_mantem_os_ids_das_pranchas_e_das_vistas() {
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let c1 = chapa_com_numero(&p, ids[0], 1);
    furar(&mut p, c1, 100.0, 100.0);
    let op = com_ficha();
    let pl1 = plano(&p, &op, &todos());
    let r1 = aplicar_caderno_dos_moveis(&mut p, &pl1)
        .expect("aplicar 1")
        .0;
    let pl2 = plano(&p, &op, &todos());
    let r2 = aplicar_caderno_dos_moveis(&mut p, &pl2)
        .expect("aplicar 2")
        .0;
    assert!(!fichas_do_plano(&pl1).is_empty());
    assert_eq!(r1.pranchas_criadas, r2.pranchas_criadas);
    assert_eq!(r1.vistas_criadas, r2.vistas_criadas);
}

#[test]
fn ficha_movel_que_ganha_um_furo_fica_mudou_e_regerar_resolve() {
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let op = com_ficha();
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty());
    let c1 = chapa_com_numero(&p, ids[0], 1);
    furar(&mut p, c1, 100.0, 100.0);
    assert_eq!(de_mudanca(&p).len(), 1, "{:?}", de_mudanca(&p));
    regerar(&mut p, &op);
    assert!(de_mudanca(&p).is_empty());
}

#[test]
fn ficha_editada_com_peca_nova_com_furo_pende_e_editada_sem_ficha_nao_pende() {
    // Com ficha: a prancha editada mostra a ficha da peça 1; a peça nova tem furo e o caderno é gerado sem ficha.
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let c1 = chapa_com_numero(&p, ids[0], 1);
    furar(&mut p, c1, 100.0, 100.0);
    regerar(&mut p, &com_ficha());
    let editada = prancha_com_vista(&p, "A-01 Armário: ficha da peça 1");
    marcar_prancha_editada(&mut p, editada).expect("marcar");
    let nova = peca_extra(
        &mut p,
        ids[0],
        Papel::Divisoria,
        (0.0, 0.0, 0.0),
        (300.0, 500.0, 18.0),
    );
    furar(&mut p, nova, 50.0, 50.0);
    let numero_nova = p.obter(nova).expect("peça").numero;
    regerar(&mut p, &OpcoesDoCadernoDosMoveis::default());
    let pend = pendencias_m(&p);
    assert!(
        pend.iter().any(|x| x.tipo == TipoDePendencia::MovelMudou
            && x.descricao
                .contains(&format!("ficha da peça {numero_nova}"))),
        "{pend:?}"
    );

    // Sem ficha na prancha editada: nenhuma pendência de ficha.
    let (mut p, ids) = montar(&[BALCAO_A01]);
    let c1 = chapa_com_numero(&p, ids[0], 1);
    furar(&mut p, c1, 100.0, 100.0);
    regerar(&mut p, &OpcoesDoCadernoDosMoveis::default());
    let editada = prancha_com_vista(&p, "A-01 Armário: externa");
    marcar_prancha_editada(&mut p, editada).expect("marcar");
    let nova = peca_extra(
        &mut p,
        ids[0],
        Papel::Divisoria,
        (0.0, 0.0, 0.0),
        (300.0, 500.0, 18.0),
    );
    furar(&mut p, nova, 50.0, 50.0);
    regerar(&mut p, &OpcoesDoCadernoDosMoveis::default());
    let pend = pendencias_m(&p);
    assert!(
        !pend.iter().any(|x| x.descricao.contains("ficha da peça")),
        "{pend:?}"
    );
}
