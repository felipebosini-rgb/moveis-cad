//! A versão acompanha o desenho de cada móvel e aparece na exportação.

mod comum;
#[path = "../../chapas/tests/comum/mod.rs"]
mod comum_de_chapas;

use std::collections::{BTreeMap, BTreeSet};

use comum::{Exemplo, exemplo, mm, projeto_de_pecas, projeto_de_uma_peca};
use fabricacao::{
    DadosDoResumo, ErroExportacao, Perfil, Saidas, VersaoDoMovel, escrever_resumo, exportar,
    lista_de_versoes, pecas_do_projeto, perfis_de_fabrica, versoes_do_desenho,
};
use modelo::{
    Chapa, Face, Id, Movel, Objeto, OrigemUsinagem, Ponto2, Projeto, TipoMaterial, Transformacao,
    Usinagem,
};

fn alterar<T: Objeto>(projeto: &mut Projeto, id: Id<T>, mudar: impl FnOnce(&mut T)) {
    projeto
        .transacao("alterar", |tx| tx.alterar(id, mudar))
        .expect("alterar objeto");
}

fn chapa_do_balcao(exemplo: &Exemplo) -> Id<Chapa> {
    exemplo
        .projeto
        .chapas()
        .iter()
        .find(|(_, c)| c.movel == exemplo.balcao && c.numero == 1)
        .expect("primeira chapa do balcão")
        .0
}

fn codigo(projeto: &Projeto, movel: Id<Movel>) -> String {
    versoes_do_desenho(projeto)[&movel].clone()
}

fn perfil_de_lista() -> Perfil {
    let mut perfil = perfis_de_fabrica().remove(0);
    let saidas = &mut perfil.identificacao.saidas;
    saidas.dxf = false;
    saidas.etiquetas = false;
    saidas.plano = false;
    saidas.orcamento = false;
    perfil
}

fn resumo(projeto: &Projeto, perfil: &Perfil) -> String {
    let saida = exportar(projeto, perfil, "2026-12-04", &BTreeSet::new()).expect("exportar");
    String::from_utf8(saida.arquivos["resumo.txt"].clone()).expect("resumo em UTF-8")
}

fn secao_do_resumo(texto: &str) -> &str {
    let (_, depois_do_cabecalho) = texto.split_once("\n\n").expect("cabeçalho");
    let (secao, _) = depois_do_cabecalho
        .split_once("\n\nContagens\n")
        .expect("contagens");
    secao
}

#[test]
fn o_exemplo_tem_as_versoes_esperadas_e_as_exportacoes_sao_iguais() {
    let e = exemplo();
    let perfil = perfil_de_lista();
    let esperado = [
        ("A-01", "Balcão", "4XWW"),
        ("A-02", "Aéreo", "P3P5"),
        ("B-03", "Cômoda", "Q3G2"),
    ]
    .map(|(numero, nome, codigo)| VersaoDoMovel {
        numero: numero.into(),
        nome: nome.into(),
        codigo: codigo.into(),
    });
    assert_eq!(lista_de_versoes(&e.projeto), esperado);
    let exportar =
        || exportar(&e.projeto, &perfil, "2026-12-04", &BTreeSet::new()).expect("exportar");
    let primeira = exportar();
    assert_eq!(primeira, exportar());
    let texto = std::str::from_utf8(&primeira.arquivos["resumo.txt"]).expect("resumo em UTF-8");
    assert_eq!(
        secao_do_resumo(texto),
        "Versão do desenho, por móvel:\n  A-01 Balcão: 4XWW\n  A-02 Aéreo: P3P5\n  B-03 Cômoda: Q3G2"
    );
}

#[test]
fn nomes_da_obra_ambiente_movel_peca_e_material_com_codigo_nao_alteram_versoes() {
    let mut e = exemplo();
    let chapa = chapa_do_balcao(&e);
    let antes = versoes_do_desenho(&e.projeto);
    e.projeto
        .transacao("renomear", |tx| {
            tx.alterar_meta(|meta| meta.nome = "Outra obra".into());
            tx.alterar(e.cozinha, |a| a.nome = "Outra cozinha".into())?;
            tx.alterar(e.balcao, |m| m.nome = "Outro balcão".into())?;
            tx.alterar(chapa, |c| c.nome = Some("Outra lateral".into()))?;
            tx.alterar(e.mdf18, |m| m.nome = "Outro nome de material".into())?;
            tx.alterar(e.fita1, |m| m.nome = "Outro nome de fita".into())?;
            Ok(())
        })
        .expect("renomear objetos");
    assert_eq!(versoes_do_desenho(&e.projeto), antes);
}

#[test]
fn renomear_material_sem_codigo_altera_a_versao() {
    let mut e = exemplo();
    alterar(&mut e.projeto, e.mdf18, |m| m.codigo = "  ".into());
    let antes = codigo(&e.projeto, e.balcao);
    alterar(&mut e.projeto, e.mdf18, |m| m.nome = "MDF ártico".into());
    assert_ne!(codigo(&e.projeto, e.balcao), antes);
}

#[test]
fn mover_movel_e_chapa_mudar_ambiente_ou_numero_do_movel_preserva_a_versao() {
    let mut e = exemplo();
    let chapa = chapa_do_balcao(&e);
    let quarto = e
        .projeto
        .ambientes()
        .ids()
        .find(|&id| id != e.cozinha)
        .expect("quarto");
    let antes = versoes_do_desenho(&e.projeto);
    e.projeto
        .transacao("mover e renumerar", |tx| {
            tx.alterar_meta(|meta| meta.proximo_numero_movel = 20);
            tx.alterar(e.balcao, |m| {
                m.posicao = Transformacao::translacao(400.0, 800.0, 0.0);
                m.ambiente = quarto;
                m.numero = 19;
            })
        })
        .expect("mover e renumerar balcão");
    alterar(&mut e.projeto, chapa, |c| {
        c.posicao = Transformacao::translacao(60.0, 95.0, 42.0);
    });
    assert_eq!(versoes_do_desenho(&e.projeto), antes);
    assert!(
        lista_de_versoes(&e.projeto)
            .iter()
            .any(|v| v.numero == "B-19")
    );
}

#[test]
fn mudar_um_movel_preserva_as_versoes_dos_outros() {
    let mut e = exemplo();
    let chapa = chapa_do_balcao(&e);
    let antes = versoes_do_desenho(&e.projeto);
    alterar(&mut e.projeto, chapa, |c| c.comprimento += mm(1.0));
    let depois = versoes_do_desenho(&e.projeto);
    for (id, codigo) in antes {
        if id == e.balcao {
            assert_ne!(depois[&id], codigo);
        } else {
            assert_eq!(depois[&id], codigo);
        }
    }
}

#[test]
fn mudar_um_milimetro_muda_a_versao() {
    let mut e = exemplo();
    let chapa = chapa_do_balcao(&e);
    let antes = codigo(&e.projeto, e.balcao);
    alterar(&mut e.projeto, chapa, |c| c.largura += mm(1.0));
    assert_ne!(codigo(&e.projeto, e.balcao), antes);
}

#[test]
fn a_ordem_das_chapas_na_tabela_nao_altera_a_versao() {
    let mut p = projeto_de_pecas(2, 500.0, 400.0, 18.0);
    let ids: Vec<_> = p.chapas().ids().collect();
    alterar(&mut p, ids[0], |c| c.largura += mm(1.0));
    let antes = versoes_do_desenho(&p);
    let ordem: Vec<_> = p.chapas().iter().map(|(_, c)| c.numero).collect();
    p.transacao("trocar identificadores", |tx| {
        let a = tx.remover(ids[0])?;
        let b = tx.remover(ids[1])?;
        tx.inserir_com_id(ids[1], a)?;
        tx.inserir_com_id(ids[0], b)?;
        Ok(())
    })
    .expect("trocar identificadores das chapas");
    assert_eq!(
        p.chapas().iter().map(|(_, c)| c.numero).collect::<Vec<_>>(),
        [ordem[1], ordem[0]]
    );
    assert_eq!(versoes_do_desenho(&p), antes);
}

#[test]
fn origem_de_outra_ferragem_nao_altera_a_versao() {
    let mut e = exemplo();
    let chapa = chapa_do_balcao(&e);
    let ferragens: Vec<_> = e
        .projeto
        .ferragens()
        .iter()
        .filter(|(_, f)| f.chapas.contains(&chapa))
        .map(|(id, _)| id)
        .take(2)
        .collect();
    assert_eq!(ferragens.len(), 2);
    let antes = codigo(&e.projeto, e.balcao);
    for ferragem in ferragens {
        alterar(&mut e.projeto, chapa, |c| {
            let Usinagem::Furo { origem, .. } = &mut c.usinagens[0] else {
                panic!("furo esperado");
            };
            *origem = OrigemUsinagem::Ferragem(ferragem);
        });
        assert_eq!(codigo(&e.projeto, e.balcao), antes);
    }
}

fn furo(x: f64) -> Usinagem {
    Usinagem::Furo {
        face: Face::Principal,
        x: mm(x),
        y: mm(50.0),
        diametro: mm(5.0),
        profundidade: mm(12.0),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    }
}

#[test]
fn a_ordem_das_usinagens_nao_altera_a_versao() {
    let mut p = projeto_de_uma_peca(vec![furo(42.0), furo(28.0)], 500.0, 400.0, 18.0);
    let chapa = p.chapas().ids().next().expect("chapa");
    let antes = versoes_do_desenho(&p);
    alterar(&mut p, chapa, |c| c.usinagens.reverse());
    assert_eq!(versoes_do_desenho(&p), antes);
}

#[test]
fn trocar_material_por_outro_registro_com_o_mesmo_codigo_preserva_a_versao() {
    let mut e = exemplo();
    let chapa = chapa_do_balcao(&e);
    let antes = codigo(&e.projeto, e.balcao);
    let mut material = e.projeto.materiais().obter(e.mdf18).expect("MDF").clone();
    material.nome = "Outra cópia de MDF".into();
    material.revisao += 1;
    e.projeto
        .transacao("trocar material", |tx| {
            let outro = tx.inserir(material);
            assert_ne!(outro, e.mdf18);
            tx.alterar(chapa, |c| c.material = outro)
        })
        .expect("trocar material");
    assert_eq!(codigo(&e.projeto, e.balcao), antes);
}

#[test]
fn trocar_material_muda_a_versao() {
    let mut e = exemplo();
    let chapa = chapa_do_balcao(&e);
    let antes = codigo(&e.projeto, e.balcao);
    let outro = e
        .projeto
        .materiais()
        .iter()
        .find(|(id, m)| {
            *id != e.mdf18
                && matches!(m.tipo, TipoMaterial::Chapa { espessura, .. } if espessura == mm(18.0))
        })
        .expect("outro MDF de mesma espessura")
        .0;
    alterar(&mut e.projeto, chapa, |c| c.material = outro);
    assert_ne!(codigo(&e.projeto, e.balcao), antes);
}

fn projeto_com_recorte() -> Exemplo {
    let mut e = exemplo();
    let chapa = chapa_do_balcao(&e);
    alterar(&mut e.projeto, chapa, |c| {
        c.usinagens.push(Usinagem::Recorte {
            origem: OrigemUsinagem::Manual,
            fita: Some(e.fita1),
            contorno: vec![
                Ponto2::novo(mm(0.0), mm(0.0)),
                Ponto2::novo(mm(20.0), mm(0.0)),
                Ponto2::novo(mm(0.0), mm(20.0)),
            ],
        });
    });
    e
}

#[test]
fn recorte_com_a_mesma_fita_em_projetos_com_ids_distintos_preserva_a_versao() {
    let a = projeto_com_recorte();
    let b = projeto_com_recorte();
    assert_ne!(a.mdf18, b.mdf18);
    assert_ne!(a.fita1, b.fita1);
    assert_eq!(lista_de_versoes(&a.projeto), lista_de_versoes(&b.projeto));
}

#[test]
fn tirar_ou_por_fita_muda_a_versao() {
    let mut e = exemplo();
    let chapa = chapa_do_balcao(&e);
    let original = codigo(&e.projeto, e.balcao);
    alterar(&mut e.projeto, chapa, |c| c.fitas.c1 = None);
    let sem_fita = codigo(&e.projeto, e.balcao);
    assert_ne!(sem_fita, original);
    alterar(&mut e.projeto, chapa, |c| c.fitas.c1 = Some(e.fita1));
    assert_eq!(codigo(&e.projeto, e.balcao), original);
}

#[test]
fn mudar_a_espessura_da_fita_muda_a_versao() {
    let mut e = exemplo();
    let antes = codigo(&e.projeto, e.balcao);
    alterar(&mut e.projeto, e.fita1, |m| {
        let TipoMaterial::Fita { espessura, .. } = &mut m.tipo else {
            panic!("fita esperada");
        };
        *espessura = mm(1.5);
    });
    assert_ne!(codigo(&e.projeto, e.balcao), antes);
}

#[test]
fn mover_um_furo_muda_a_versao() {
    let mut e = exemplo();
    let chapa = chapa_do_balcao(&e);
    let antes = codigo(&e.projeto, e.balcao);
    alterar(&mut e.projeto, chapa, |c| {
        let Usinagem::Furo { x, .. } = &mut c.usinagens[0] else {
            panic!("furo esperado");
        };
        *x += mm(1.0);
    });
    assert_ne!(codigo(&e.projeto, e.balcao), antes);
}

fn prateleira(e: &Exemplo) -> Id<Chapa> {
    e.projeto
        .chapas()
        .iter()
        .find(|(_, c)| c.movel == e.balcao && c.e_prateleira())
        .expect("prateleira")
        .0
}

#[test]
fn criar_ou_apagar_uma_peca_muda_a_versao() {
    let mut e = exemplo();
    let id = prateleira(&e);
    let antes = codigo(&e.projeto, e.balcao);
    let mut nova = e.projeto.chapas().obter(id).expect("prateleira").clone();
    nova.numero = 0;
    let (novo_id, _) = e
        .projeto
        .transacao("inserir", |tx| Ok(tx.inserir(nova)))
        .expect("inserir prateleira");
    let com_peca = codigo(&e.projeto, e.balcao);
    assert_ne!(com_peca, antes);
    e.projeto
        .transacao("remover", |tx| tx.remover(novo_id))
        .expect("remover prateleira");
    assert_eq!(codigo(&e.projeto, e.balcao), antes);
}

#[test]
fn apagar_prateleira_e_inserir_outra_igual_muda_a_versao_pelo_numero() {
    let mut e = exemplo();
    let id = prateleira(&e);
    let antes = codigo(&e.projeto, e.balcao);
    let (novo, _) = e
        .projeto
        .transacao("trocar prateleira", |tx| {
            let mut peca = tx.remover(id)?;
            let numero = peca.numero;
            peca.numero = 0;
            Ok((tx.inserir(peca), numero))
        })
        .expect("trocar prateleira");
    assert_ne!(
        e.projeto
            .chapas()
            .obter(novo.0)
            .expect("nova prateleira")
            .numero,
        novo.1
    );
    assert_ne!(codigo(&e.projeto, e.balcao), antes);
}

#[test]
fn mudar_limite_do_desconto_muda_a_versao() {
    let mut receita = comum_de_chapas::exemplo_especificacao();
    receita.padrao.fita.desconta_a_partir_de = Some(mm(1.0));
    let mut p = comum_de_chapas::projeto_com(Some(receita));
    let movel = comum_de_chapas::id(comum_de_chapas::MOVEL);
    chapas::recalcular_movel(
        &mut p,
        movel,
        &mut chapas::IdsSequenciais::novo(comum_de_chapas::INICIO_IDS),
    )
    .expect("gerar chapas do móvel");
    let antes = codigo(&p, movel);
    alterar(&mut p, movel, |m| {
        m.receita
            .as_mut()
            .expect("receita")
            .padrao
            .fita
            .desconta_a_partir_de = None;
    });
    assert_ne!(codigo(&p, movel), antes);
}

#[test]
fn moveis_identicos_com_numeros_distintos_tem_o_mesmo_codigo() {
    let mut p = projeto_de_pecas(2, 500.0, 400.0, 18.0);
    let (id, movel) = p.moveis().iter().next().expect("móvel");
    let mut copia = movel.clone();
    copia.numero = 0;
    copia.proximo_numero_peca = 1;
    copia.nome = "Segundo móvel".into();
    let chapas: Vec<_> = p.chapas().iter().map(|(_, c)| c.clone()).collect();
    let (segundo, _) = p
        .transacao("copiar móvel", |tx| {
            let segundo = tx.inserir_movel(copia);
            for mut chapa in chapas {
                chapa.movel = segundo;
                tx.inserir(chapa);
            }
            Ok(segundo)
        })
        .expect("copiar móvel");
    let versoes = versoes_do_desenho(&p);
    assert_eq!(versoes[&id], versoes[&segundo]);
}

#[test]
fn dois_perfis_com_medidas_de_corte_distintas_tem_a_mesma_versao_no_resumo() {
    let e = exemplo();
    let a = perfil_de_lista();
    let mut b = a.clone();
    b.medidas.sobra_esquadrejar = mm(2.0);
    let pecas_a = pecas_do_projeto(&e.projeto, &a);
    let pecas_b = pecas_do_projeto(&e.projeto, &b);
    assert_ne!(pecas_a[0].comprimento_corte, pecas_b[0].comprimento_corte);
    assert_eq!(
        secao_do_resumo(&resumo(&e.projeto, &a)),
        secao_do_resumo(&resumo(&e.projeto, &b))
    );
}

fn projeto_com_movel_sem_numero() -> Projeto {
    let mut p = projeto_de_pecas(1, 500.0, 400.0, 18.0);
    let id = p.moveis().ids().next().expect("móvel");
    alterar(&mut p, id, |m| m.numero = 0);
    p
}

#[test]
fn o_movel_de_numero_zero_aparece_como_a_00_na_lista_e_no_resumo() {
    let p = projeto_com_movel_sem_numero();
    let versoes = lista_de_versoes(&p);
    assert_eq!(versoes[0].numero, "A-00");

    let dados = DadosDoResumo {
        obra: &p.meta().nome,
        perfil: &perfil_de_lista(),
        data: "2026-12-04",
        versoes_do_desenho: &versoes,
        pecas: 1,
        linhas_lista: None,
        linhas_orcamento: None,
        ferragens_linhas: 0,
        ferragens_por_unidade: &BTreeMap::new(),
        verificacoes: &[],
        saidas_bloqueadas: Saidas::NENHUMA,
        dxf: None,
        etiquetas: None,
        plano: None,
        chapas: None,
        ferragens_que_furam: &[],
        informacoes_do_plano: &[],
        arquivos: &BTreeMap::new(),
    };
    let texto = String::from_utf8(escrever_resumo(&dados)).expect("resumo em UTF-8");
    assert_eq!(
        secao_do_resumo(&texto),
        format!(
            "Versão do desenho, por móvel:\n  A-00 Armário: {}",
            versoes[0].codigo
        )
    );
}

#[test]
fn o_movel_de_numero_zero_continua_bloqueado_na_exportacao() {
    let p = projeto_com_movel_sem_numero();
    let resultado = exportar(&p, &perfil_de_lista(), "2026-12-04", &BTreeSet::new());
    let Err(ErroExportacao::Bloqueada { erros, .. }) = resultado else {
        panic!("exportação deveria bloquear o móvel sem número: {resultado:?}");
    };
    assert!(erros.iter().any(|erro| erro.codigo == "FB012"), "{erros:?}");
}

#[test]
fn nome_com_quebra_de_linha_ocupa_uma_linha_no_resumo() {
    let mut e = exemplo();
    alterar(&mut e.projeto, e.balcao, |m| {
        m.nome = "Balcão\r\nembaixo\tdo tampo".into()
    });
    let texto = resumo(&e.projeto, &perfil_de_lista());
    let secao = secao_do_resumo(&texto);
    assert_eq!(secao.lines().count(), 4);
    assert!(secao.contains("  A-01 Balcão  embaixo do tampo: 4XWW"));
}

#[test]
fn projeto_sem_pecas_mostra_a_mensagem_no_resumo() {
    let p = projeto_de_pecas(0, 500.0, 400.0, 18.0);
    assert_eq!(p.moveis().len(), 1);
    assert!(lista_de_versoes(&p).is_empty());
    assert!(versoes_do_desenho(&p).is_empty());
    assert_eq!(
        secao_do_resumo(&resumo(&p, &perfil_de_lista())),
        "Versão do desenho: sem peças"
    );
}
