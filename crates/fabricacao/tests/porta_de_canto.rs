//! Porta de canto em L (F-PR1, motor 9) na exportação: a lista de corte tem as duas folhas e a
//! lista de compras tem as dobradiças de ligação e as de caneco da porta.

#![allow(dead_code)]

#[path = "../../chapas/tests/comum/mod.rs"]
mod cc;
mod comum;

use std::collections::BTreeSet;

use chapas::catalogo::CatalogoMapa;
use chapas::pontos_de_partida::MateriaisPartida;
use fabricacao::{ErroExportacao, Exportacao, chave_do_aviso, exportar, perfis_de_fabrica};
use modelo::{
    Base, Canto, Conferencia, Conteudo, Frente, Item, ItemFerragem, Lado, Passa, Projeto, Receita,
    RegraFuracao, Sobreposicao, Tampo, TipoDeCanto, TipoFrente, Trecho, Vao,
};

const DATA: &str = "2026-12-09";
/// Id do item de dobradiça de ligação neste teste.
const LIGACAO: u128 = 50;

fn molde() -> Receita {
    let materiais = MateriaisPartida {
        caixa: cc::id(cc::MDF18),
        fundo: cc::id(cc::MDF6),
        frente: cc::id(cc::MDF18),
        fita_caixa: Some(cc::id(cc::FITA)),
        fita_frente: Some(cc::id(cc::FITA)),
    };
    chapas::pontos_de_partida::balcao(&materiais, &cc::ferragens_partida())
}

fn trecho(largura: f64, raiz: Vao) -> Trecho {
    let mut t = molde().trechos.remove(0);
    t.caixa.largura = cc::mm(largura);
    t.caixa.altura = cc::mm(720.0);
    t.caixa.profundidade = cc::mm(560.0);
    t.caixa.base = Base::Chao;
    t.caixa.tampo = Tampo::Inteiro;
    t.interior = raiz;
    t.frentes = Vec::new();
    t
}

fn livre(no: u32, itens: Vec<Item>) -> Vao {
    Vao {
        no,
        conteudo: Conteudo::Livre(itens),
    }
}

/// O L com a porta de canto: A (passa, 900 mm) com uma prateleira no vão que a porta cobre, e B
/// (para, 340 mm) com o vão do canto vazio.
fn l_com_porta_de_canto() -> Receita {
    let a = trecho(
        900.0,
        livre(
            10,
            vec![Item::PrateleirasRegulaveis {
                no: 11,
                quantidade: 1,
                recuo: cc::mm(20.0),
            }],
        ),
    );
    let b = trecho(340.0, livre(20, vec![]));
    let mut r = molde();
    r.trechos = vec![a, b];
    r.cantos = vec![Canto {
        virada: Lado::Direita,
        passa: Passa::Primeiro,
        tipo: TipoDeCanto::Aberto,
        regua: cc::mm(0.0),
    }];
    r.proximo_no = 100;
    r.trechos[0].frentes = vec![Frente {
        no: 30,
        cobre: vec![10],
        tipo: TipoFrente::PortaDeCanto,
        sobreposicao: Sobreposicao::Total,
        dobradica: Some(cc::id(cc::DOBRADICA)),
        puxador: None,
        pistao: None,
        ligacao: Some(cc::id(LIGACAO)),
        correr: None,
    }];
    r
}

/// O projeto do L de canto, com o catálogo de teste mais a dobradiça de ligação; as ferragens
/// conferidas, como a exportação pede.
fn projeto_do_l() -> Projeto {
    let mut lista = cc::itens();
    lista.push((
        cc::id(LIGACAO),
        cc::item("dobradica de ligacao", RegraFuracao::dobradica_de_ligacao()),
    ));
    let cat = CatalogoMapa {
        materiais: cc::materiais().into_iter().collect(),
        itens: lista.clone().into_iter().collect(),
    };
    let mut proj = Projeto::novo("teste");
    proj.transacao("montar", |tx| {
        for (i, m) in cat.materiais.clone() {
            tx.inserir_com_id(i, m)?;
        }
        for (i, it) in lista.clone() {
            tx.inserir_com_id(i, it)?;
        }
        tx.inserir_com_id(
            cc::id(cc::AMBIENTE),
            modelo::Ambiente {
                codigo: 0,
                nome: "Cozinha".into(),
                pe_direito: 2600.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            },
        )?;
        tx.inserir_com_id(
            cc::id(cc::MOVEL),
            modelo::Movel {
                proximo_numero_peca: 1,
                ambiente: cc::id(cc::AMBIENTE),
                nome: "Móvel".into(),
                posicao: modelo::Transformacao::identidade(),
                receita: Some(l_com_porta_de_canto()),
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            },
        )?;
        Ok(())
    })
    .expect("montar projeto");
    proj.transacao("conferir", |tx| {
        tx.numerar_moveis_sem_numero();
        for (i, _) in lista.clone() {
            tx.alterar(i, |it: &mut ItemFerragem| {
                it.conferido_em = Some(Conferencia {
                    data: DATA.into(),
                    por: "teste".into(),
                })
            })?;
        }
        Ok(())
    })
    .unwrap();
    let mut ids = chapas::IdsSequenciais::novo(cc::INICIO_IDS);
    let (resumo, _) =
        chapas::recalcular_movel(&mut proj, cc::id(cc::MOVEL), &mut ids).expect("recalcular");
    assert!(
        resumo.pendencias.is_empty(),
        "pendências do motor: {:?}",
        resumo.pendencias
    );
    proj
}

/// A exportação do perfil "Fornecedor padrão", aceitando **só** os avisos que o L sem a porta de
/// canto também tem (conferido com o mesmo L sem a frente): a furação de borda (L1 e L2) das bases
/// e tampos de A e B, que a máquina do perfil não faz e vai para a bancada (FB006). Vêm das
/// junções da caixa, como em `canto_aberto.rs`. Qualquer outro aviso, ou um número diferente, é
/// falha: a porta de canto não pode ganhar aviso em silêncio.
fn exportacao(p: &Projeto) -> Exportacao {
    let perfil = perfis_de_fabrica().remove(2);
    match exportar(p, &perfil, DATA, &BTreeSet::new()) {
        Ok(e) => e,
        Err(ErroExportacao::Bloqueada {
            erros,
            avisos_pendentes,
        }) => {
            assert!(erros.is_empty(), "{erros:#?}");
            for aviso in &avisos_pendentes {
                assert!(
                    aviso.codigo == "FB006"
                        && (aviso.mensagem.contains("(Base ")
                            || aviso.mensagem.contains("(Tampo "))
                        && aviso.mensagem.contains("borda L1, borda L2"),
                    "aviso que a porta de canto não devia ter: {aviso:#?}"
                );
            }
            assert_eq!(avisos_pendentes.len(), 4, "{avisos_pendentes:#?}");
            let aceitos = avisos_pendentes.iter().map(chave_do_aviso).collect();
            exportar(p, &perfil, DATA, &aceitos).expect("sai com os avisos aceitos")
        }
        Err(outro) => panic!("{outro}"),
    }
}

#[test]
fn lista_da_porta_de_canto_tem_as_duas_folhas_e_as_ligacoes_na_compra() {
    let e = exportacao(&projeto_do_l());
    let lista = String::from_utf8(e.arquivos["lista.csv"].clone()).unwrap();
    let linhas: Vec<&str> = lista.lines().collect();
    // As duas folhas da porta de canto: a de P (715 × 315,5 de corte) e a de S (715 × 335,0), cada
    // uma com a fita nas quatro bordas.
    let folha_p: Vec<&&str> = linhas
        .iter()
        .filter(|l| l.contains(";Porta A;1;715,0;315,5;18,0;"))
        .collect();
    assert_eq!(folha_p.len(), 1, "{linhas:#?}");
    let folha_s: Vec<&&str> = linhas
        .iter()
        .filter(|l| l.contains(";Porta A;1;715,0;335,0;18,0;"))
        .collect();
    assert_eq!(folha_s.len(), 1, "{linhas:#?}");
    // A compra: duas dobradiças de ligação, e as duas dobradiças de caneco da folha de P.
    assert!(
        linhas
            .iter()
            .any(|l| l.starts_with(";dobradica de ligacao;2;")),
        "{linhas:#?}"
    );
    assert!(
        linhas.iter().any(|l| l.starts_with(";dobradica;2;")),
        "{linhas:#?}"
    );
}
