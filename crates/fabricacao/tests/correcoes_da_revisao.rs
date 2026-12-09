//! Correções da revisão do PR 1: erro só de usinagem não trava a lista, FB011 em toda medida
//! escrita, ferragens por comprimento e unidade de compra, grupos de peças iguais.

mod comum;

use std::collections::BTreeSet;

use fabricacao::perfil::{DescontoFita, MedidaEnviada};
use fabricacao::{
    ErroExportacao, escrever_orcamento, exportar, ferragens_do_projeto, pecas_do_projeto,
    perfis_de_fabrica,
};
use modelo::*;

const DATA: &str = "2026-12-04";

fn chapa_id(n: u128) -> Id<Chapa> {
    Id::de_uuid(Uuid::from_u128(n))
}

fn item_por_nome(p: &Projeto, nome: &str) -> Id<ItemFerragem> {
    p.itens_ferragem()
        .iter()
        .find(|(_, i)| i.nome == nome)
        .map(|(id, _)| id)
        .expect("item")
}

fn texto(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("utf-8")
}

/// Perfil de fábrica "Lista OpenCutList" (lista, orçamento e etiquetas).
fn perfil() -> fabricacao::Perfil {
    perfis_de_fabrica().remove(0)
}

/// Minifix sem conferência e um furo da primeira chapa pedido por uma ferragem dele.
fn com_ferragem_nao_conferida(e: &mut comum::Exemplo) {
    let minifix = item_por_nome(&e.projeto, "Minifix");
    let ferragem: Id<FerragemAplicada> = e
        .projeto
        .ferragens()
        .iter()
        .find(|(_, f)| f.item == minifix)
        .map(|(id, _)| id)
        .expect("ferragem");
    e.projeto
        .transacao("desconferir", |tx| {
            tx.alterar(minifix, |i: &mut ItemFerragem| i.conferido_em = None)?;
            tx.alterar(chapa_id(1), |c: &mut Chapa| {
                if let Usinagem::Furo { origem, .. } = &mut c.usinagens[0] {
                    *origem = OrigemUsinagem::Ferragem(ferragem);
                }
            })
        })
        .expect("transação");
}

#[test]
fn fb009_nao_trava_lista_nem_orcamento() {
    let mut e = comum::exemplo();
    com_ferragem_nao_conferida(&mut e);
    let x = exportar(&e.projeto, &perfil(), DATA, &BTreeSet::new())
        .unwrap_or_else(|erro| panic!("FB009 travou a exportação: {erro:?}"));
    assert_eq!(
        x.arquivos.keys().map(String::as_str).collect::<Vec<_>>(),
        ["etiquetas.pdf", "lista.csv", "orcamento.csv", "resumo.txt"]
    );
    let resumo = texto(&x.arquivos["resumo.txt"]);
    assert!(resumo.contains("Erros"), "{resumo}");
    assert!(resumo.contains("FB009"), "{resumo}");
    assert!(resumo.contains("Saídas bloqueadas"), "{resumo}");
    assert!(
        x.verificacoes
            .iter()
            .any(|v| v.codigo == "FB009" && v.nivel == fabricacao::Nivel::Erro)
    );
}

#[test]
fn fornecedor_padrao_com_fb009_nao_gera_dxf_e_geradas_diz_o_que_saiu() {
    let mut e = comum::exemplo();
    com_ferragem_nao_conferida(&mut e);
    // "Fornecedor padrão (OpenCutList + DXF genérico)": lista, orçamento, etiquetas, DXF, plano.
    let padrao = perfis_de_fabrica().remove(2);
    assert!(padrao.identificacao.saidas.dxf);
    let x = exportar(&e.projeto, &padrao, DATA, &BTreeSet::new())
        .unwrap_or_else(|erro| panic!("FB009 travou a exportação: {erro:?}"));
    // FB009 bloqueia a usinagem: nenhum DXF sai, mesmo com o DXF ligado no perfil.
    assert!(
        x.arquivos.keys().all(|k| !k.starts_with("dxf/")),
        "{:?}",
        x.arquivos.keys().collect::<Vec<_>>()
    );
    assert!(!x.geradas.dxf);
    // O que não depende de usinagem saiu e está em `geradas`.
    assert!(x.geradas.lista && x.geradas.orcamento);
    assert!(x.arquivos.contains_key("lista.csv") && x.arquivos.contains_key("orcamento.csv"));
    // O resumo só chama de bloqueada a saída ligada (o DXF; nunca uma desligada).
    let resumo = texto(&x.arquivos["resumo.txt"]);
    let linha = resumo
        .lines()
        .find(|l| l.starts_with("Saídas bloqueadas"))
        .expect("linha");
    assert!(linha.to_lowercase().contains("dxf"), "{linha}");
}

#[test]
fn saida_desligada_nao_aparece_como_bloqueada_no_resumo() {
    let mut e = comum::exemplo();
    com_ferragem_nao_conferida(&mut e);
    // Perfil 1 ("Lista OpenCutList") não liga o DXF: FB009 não bloqueia nada que o perfil use.
    let x = exportar(&e.projeto, &perfil(), DATA, &BTreeSet::new()).expect("exporta");
    let resumo = texto(&x.arquivos["resumo.txt"]);
    let linha = resumo
        .lines()
        .find(|l| l.starts_with("Saídas bloqueadas"))
        .expect("linha");
    assert!(!linha.to_lowercase().contains("dxf"), "{linha}");
    assert!(x.geradas.lista && x.geradas.orcamento && !x.geradas.dxf);
}

#[test]
fn fb004_e_fb005_tambem_so_bloqueiam_a_usinagem() {
    let e = comum::exemplo();
    let mut p = perfil();
    // Nenhuma broca serve para os furos da peça: FB004. Profundidade máxima 1 mm: FB005.
    p.usinagem.brocas = vec![Medida::de_mm(3.0).expect("mm")];
    p.usinagem.profundidade_maxima = Some(Medida::de_mm(1.0).expect("mm"));
    let x = exportar(&e.projeto, &p, DATA, &BTreeSet::new()).expect("lista e orçamento saem");
    assert!(x.arquivos.contains_key("lista.csv"));
    assert!(x.arquivos.contains_key("orcamento.csv"));
    let codigos: Vec<&str> = x.verificacoes.iter().map(|v| v.codigo).collect();
    assert!(codigos.contains(&"FB004"), "{codigos:?}");
    assert!(codigos.contains(&"FB005"), "{codigos:?}");
}

#[test]
fn erro_geral_bloqueia_tudo() {
    let mut e = comum::exemplo();
    // Móvel sem receita e a chapa de FB003: espessura que o fornecedor não trabalha.
    e.projeto
        .transacao("espessura", |tx| {
            tx.alterar(chapa_id(1), |c: &mut Chapa| {
                c.espessura = Medida::de_mm(7.0).expect("mm")
            })
        })
        .expect("transação");
    let mut p = perfil();
    p.medidas.espessuras_aceitas = vec![Medida::de_mm(18.0).expect("mm")];
    let r = exportar(&e.projeto, &p, DATA, &BTreeSet::new());
    let Err(ErroExportacao::Bloqueada { erros, .. }) = r else {
        panic!("esperava bloqueio: {r:?}");
    };
    assert!(erros.iter().any(|v| v.codigo == "FB003"), "{erros:#?}");
}

#[test]
fn fb011_avisa_a_coluna_de_corte_arredondada_mesmo_enviando_o_final() {
    let e = comum::exemplo();
    let mut p = perfil();
    p.medidas.medida_enviada = MedidaEnviada::Final;
    p.medidas.casas_decimais = 0;
    p.medidas.desconto_fita = DescontoFita::DescontaAPartirDe(Medida::de_mm(0.4).expect("mm"));
    let r = exportar(&e.projeto, &p, DATA, &BTreeSet::new());
    let Err(ErroExportacao::Bloqueada {
        avisos_pendentes, ..
    }) = r
    else {
        panic!("esperava aviso FB011: {r:?}");
    };
    let fb011: Vec<_> = avisos_pendentes
        .iter()
        .filter(|v| v.codigo == "FB011")
        .collect();
    assert!(
        fb011
            .iter()
            .any(|v| v.mensagem.contains("comprimento de corte") && v.mensagem.contains("gaveta")),
        "{fb011:#?}"
    );
    // Sem a lista ligada, nada é escrito com menos casas: sem aviso.
    p.identificacao.saidas.lista = false;
    let r = exportar(&e.projeto, &p, DATA, &BTreeSet::new());
    if let Err(ErroExportacao::Bloqueada {
        avisos_pendentes, ..
    }) = r
    {
        assert!(avisos_pendentes.iter().all(|v| v.codigo != "FB011"));
    }
}

#[test]
fn fb011_avisa_a_espessura_arredondada() {
    let mut e = comum::exemplo();
    e.projeto
        .transacao("espessura", |tx| {
            tx.alterar(chapa_id(1), |c: &mut Chapa| {
                c.espessura = Medida::de_mm(18.5).expect("mm");
            })
        })
        .expect("transação");
    let mut p = perfil();
    p.medidas.casas_decimais = 0;
    p.medidas.espessuras_aceitas = vec![];
    let r = exportar(&e.projeto, &p, DATA, &BTreeSet::new());
    let Err(ErroExportacao::Bloqueada {
        avisos_pendentes,
        erros,
    }) = r
    else {
        panic!("esperava aviso FB011: {r:?}");
    };
    assert!(
        avisos_pendentes
            .iter()
            .any(|v| v.codigo == "FB011" && v.mensagem.contains("espessura")),
        "{avisos_pendentes:#?} {erros:#?}"
    );
}

fn corredica(tx: &mut Tx<'_>, por_unidade: u32) -> Id<ItemFerragem> {
    tx.inserir(ItemFerragem {
        forma: Default::default(),
        nome: "Corrediça telescópica".into(),
        codigo: "COR".into(),
        revisao: 1,
        tipo: "corredica".into(),
        unidade: "par".into(),
        pecas_por_unidade: por_unidade,
        codigos_externos: Default::default(),
        regra: RegraFuracao::corredica_telescopica(),
        conferido_em: None,
    })
}

fn aplicar(tx: &mut Tx<'_>, movel: Id<Movel>, item: Id<ItemFerragem>, nominal: f64) {
    tx.inserir(FerragemAplicada {
        movel,
        item,
        origem: Origem::Manual,
        chapas: vec![chapa_id(1)],
        posicao: Medida::ZERO,
        afastamento: None,
        comprimento_nominal: Some(Medida::de_mm(nominal).expect("mm")),
        etiquetas: vec![],
    });
}

#[test]
fn corredicas_de_comprimentos_diferentes_sao_linhas_diferentes_em_unidades_de_compra() {
    let mut e = comum::exemplo();
    let balcao = e.balcao;
    e.projeto
        .transacao("corrediças", |tx| {
            let item = corredica(tx, 2);
            // 350 mm: 2 aplicadas (uma por lado) = 1 par. 500 mm: 3 aplicadas = 2 pares.
            for nominal in [350.0, 350.0, 500.0, 500.0, 500.0] {
                aplicar(tx, balcao, item, nominal);
            }
            Ok(())
        })
        .expect("transação");
    let p = perfil();
    let ferragens = ferragens_do_projeto(&e.projeto, &p);
    let c: Vec<_> = ferragens
        .iter()
        .filter(|f| f.nome.starts_with("Corrediça") && f.nome_ambiente == "Cozinha")
        .map(|f| (f.nome.as_str(), f.aplicadas, f.quantidade))
        .collect();
    assert_eq!(
        c,
        [
            ("Corrediça telescópica 350", 2, 1),
            ("Corrediça telescópica 500", 3, 2)
        ]
    );
    // A corrediça do projeto de exemplo, no Quarto: 350 (2 aplicadas = 1 par) e 450 (4 = 2 pares).
    let q: Vec<_> = ferragens
        .iter()
        .filter(|f| f.nome.starts_with("Corrediça") && f.nome_ambiente == "Quarto")
        .map(|f| (f.nome.as_str(), f.aplicadas, f.quantidade))
        .collect();
    assert_eq!(
        q,
        [
            ("Corrediça telescópica 350", 2, 1),
            ("Corrediça telescópica 450", 4, 2)
        ]
    );
    // Quem se compra uma a uma continua igual: o minifix do exemplo.
    let minifix = ferragens
        .iter()
        .find(|f| f.nome == "Minifix")
        .expect("minifix");
    assert_eq!((minifix.aplicadas, minifix.quantidade), (4, 4));
    // E o orçamento escreve as unidades de compra.
    let pecas = pecas_do_projeto(&e.projeto, &p);
    let orcamento = texto(&escrever_orcamento(&e.projeto, &pecas, &ferragens));
    assert!(
        orcamento.contains(";Corrediça telescópica 350;1;"),
        "{orcamento}"
    );
    assert!(
        orcamento.contains(";Corrediça telescópica 500;2;"),
        "{orcamento}"
    );
}

#[test]
fn kit_indivisivel_arredonda_por_ambiente_e_nao_se_divide_entre_ambientes() {
    // `pecas_por_unidade` é de kit indivisível (par de corrediça): uma aplicada sozinha em
    // cada ambiente ainda leva um kit inteiro em cada um (2 no total), não "meio par" cada.
    let mut e = comum::exemplo();
    let balcao = e.balcao;
    let item = item_por_nome(&e.projeto, "Corrediça telescópica");
    e.projeto
        .transacao("uma corrediça na cozinha", |tx| {
            aplicar(tx, balcao, item, 350.0);
            Ok(())
        })
        .expect("transação");
    let ferragens = ferragens_do_projeto(&e.projeto, &perfil());
    let c350: Vec<_> = ferragens
        .iter()
        .filter(|f| f.nome == "Corrediça telescópica 350")
        .map(|f| (f.nome_ambiente.as_str(), f.aplicadas, f.quantidade))
        .collect();
    assert_eq!(c350, [("Cozinha", 1, 1), ("Quarto", 2, 1)]);
}

#[test]
fn pecas_pares_agrupam_mesmo_com_furos_de_ferragens_diferentes() {
    let mut e = comum::exemplo();
    let minifix = item_por_nome(&e.projeto, "Minifix");
    let balcao = e.balcao;
    e.projeto
        .transacao("furos de ferragem", |tx| {
            for n in [4u128, 5u128] {
                let f = tx.inserir(FerragemAplicada {
                    movel: balcao,
                    item: minifix,
                    origem: Origem::Manual,
                    chapas: vec![chapa_id(n), chapa_id(1)],
                    posicao: Medida::ZERO,
                    afastamento: None,
                    comprimento_nominal: None,
                    etiquetas: vec![],
                });
                tx.alterar(chapa_id(n), |c: &mut Chapa| {
                    if let Usinagem::Furo { origem, .. } = &mut c.usinagens[0] {
                        *origem = OrigemUsinagem::Ferragem(f);
                    }
                })?;
            }
            Ok(())
        })
        .expect("transação");
    let p = perfil();
    let x = exportar(&e.projeto, &p, DATA, &BTreeSet::new()).expect("exporta");
    let lista = texto(&x.arquivos["lista.csv"]);
    let prateleiras: Vec<&str> = lista
        .lines()
        .filter(|l| l.contains(";Prateleira;"))
        .collect();
    assert_eq!(prateleiras.len(), 1, "{prateleiras:#?}");
    // A coluna Número traz todos os números do grupo, separados por espaço.
    assert!(
        prateleiras[0].starts_with("A-01-04 A-01-05;Prateleira;2;"),
        "{prateleiras:#?}"
    );
}

#[test]
fn grupo_nao_mistura_moveis() {
    let mut e = comum::exemplo();
    let aereo = e
        .projeto
        .moveis()
        .iter()
        .find(|(_, m)| m.nome == "Aéreo")
        .map(|(id, _)| id)
        .expect("aéreo");
    // A segunda prateleira passa para outro móvel do mesmo ambiente.
    e.projeto
        .transacao("mover", |tx| {
            tx.alterar(chapa_id(5), |c: &mut Chapa| c.movel = aereo)
        })
        .expect("transação");
    let x = exportar(&e.projeto, &perfil(), DATA, &BTreeSet::new()).expect("exporta");
    let lista = texto(&x.arquivos["lista.csv"]);
    let prateleiras: Vec<&str> = lista
        .lines()
        .filter(|l| l.contains(";Prateleira;"))
        .collect();
    assert_eq!(prateleiras.len(), 2, "{prateleiras:#?}");
    assert!(prateleiras.iter().all(|l| l.contains(";Prateleira;1;")));
    assert!(prateleiras.iter().any(|l| l.contains(";Balcão;")));
    assert!(prateleiras.iter().any(|l| l.contains(";Aéreo;")));
}
