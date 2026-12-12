//! `moveis_afetados`: quais móveis um registro de transação obriga a conferir de novo.

mod verificacao;

use std::collections::BTreeSet;

use chapas::verificacao::{Contexto, moveis_afetados, verificar_com, verificar_moveis_com};
use modelo::*;
use verificacao::*;

const OUTRO: u128 = MOVEL + 1;
const CHAPA_DO_OUTRO: u128 = 900;
const FERRAGEM_DO_OUTRO: u128 = 340;
const MATERIAL_DO_OUTRO: u128 = 77;
const MATERIAL_SOLTO: u128 = 78;

fn a() -> Id<Movel> {
    id(MOVEL)
}

fn b() -> Id<Movel> {
    id(OUTRO)
}

fn conjunto(ids: &[Id<Movel>]) -> BTreeSet<Id<Movel>> {
    ids.iter().copied().collect()
}

/// O armário (móvel A) e um móvel livre B com uma chapa de material próprio, uma ferragem que
/// une a chapa de B à lateral esquerda de A e um material que ninguém usa.
fn projeto() -> Projeto {
    let mut c = Cenario::armario();
    c.materiais.insert(
        MATERIAL_DO_OUTRO,
        material_chapa("MDF Cinza 15", "MDF-CZ-15", 15.0, false),
    );
    c.materiais.insert(
        MATERIAL_SOLTO,
        material_chapa("MDF Preto 15", "MDF-PT-15", 15.0, false),
    );
    let mut p = c.construir();
    p.transacao("segundo móvel", |tx| {
        tx.inserir_com_id(
            b(),
            Movel {
                proximo_numero_peca: 1,
                ambiente: id(AMBIENTE),
                nome: "Livre".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            },
        )?;
        let mut chapa_b = chapa_alinhada(
            Papel::Outro("Peça".into()),
            0,
            [300.0, 300.0, 15.0],
            [(0, true), (1, true), (2, true)],
            [0.0, 0.0, 0.0],
            MATERIAL_DO_OUTRO,
        );
        chapa_b.movel = b();
        chapa_b.origem = Origem::Manual;
        tx.inserir_com_id(id::<Chapa>(CHAPA_DO_OUTRO), chapa_b)?;
        tx.inserir_com_id(
            id::<FerragemAplicada>(FERRAGEM_DO_OUTRO),
            FerragemAplicada {
                movel: b(),
                item: id(MINIFIX),
                origem: Origem::Manual,
                chapas: vec![id(CHAPA_DO_OUTRO), id(LATERAL_ESQ)],
                posicao: Medida::ZERO,
                afastamento: None,
                comprimento_nominal: None,
                etiquetas: vec![],
            },
        )?;
        Ok(())
    })
    .expect("monta o projeto");
    p
}

/// Executa a transação e devolve os móveis afetados pelo registro dela.
fn afetados(
    projeto: &mut Projeto,
    f: impl FnOnce(&mut Tx<'_>) -> Result<(), Erro>,
) -> BTreeSet<Id<Movel>> {
    let ((), registro) = projeto.transacao("teste", f).expect("transação válida");
    moveis_afetados(projeto, &registro)
}

#[test]
fn registro_vazio_nao_afeta_ninguem() {
    let p = projeto();
    assert!(moveis_afetados(&p, &Registro::vazio("nada")).is_empty());
}

#[test]
fn movel_alterado_afeta_o_proprio_movel() {
    let mut p = projeto();
    let r = afetados(&mut p, |tx| {
        tx.alterar(b(), |m| m.nome = "Outro nome".into())?;
        Ok(())
    });
    assert_eq!(r, conjunto(&[b()]));
}

#[test]
fn chapa_alterada_afeta_o_movel_dela() {
    let mut p = projeto();
    let r = afetados(&mut p, |tx| {
        tx.alterar(id::<Chapa>(BASE), |c| c.largura = mm(500.0))?;
        Ok(())
    });
    assert_eq!(r, conjunto(&[a()]));
}

#[test]
fn chapa_unida_por_ferragem_de_outro_movel_afeta_os_dois() {
    let mut p = projeto();
    let r = afetados(&mut p, |tx| {
        tx.alterar(id::<Chapa>(LATERAL_ESQ), |c| c.largura = mm(500.0))?;
        Ok(())
    });
    assert_eq!(r, conjunto(&[a(), b()]));
}

#[test]
fn chapa_inserida_ou_removida_afeta_o_movel() {
    let mut p = projeto();
    let r = afetados(&mut p, |tx| {
        let mut nova = tx.obter(id::<Chapa>(BASE)).expect("a base existe").clone();
        nova.origem = Origem::Manual;
        tx.inserir(nova);
        Ok(())
    });
    assert_eq!(r, conjunto(&[a()]));
    let r = afetados(&mut p, |tx| {
        tx.remover(id::<Chapa>(CHAPA_DO_OUTRO))?;
        // A ferragem de B cita a chapa: sai junto.
        tx.remover(id::<FerragemAplicada>(FERRAGEM_DO_OUTRO))?;
        Ok(())
    });
    // A chapa removida era de B; a ferragem removida unia a lateral de A.
    assert_eq!(r, conjunto(&[a(), b()]));
}

#[test]
fn ferragem_alterada_afeta_o_movel_dela_e_os_das_chapas_que_une() {
    let mut p = projeto();
    let r = afetados(&mut p, |tx| {
        tx.alterar(id::<FerragemAplicada>(DOB1), |f| f.posicao = mm(200.0))?;
        Ok(())
    });
    assert_eq!(r, conjunto(&[a()]));
    let r = afetados(&mut p, |tx| {
        tx.alterar(id::<FerragemAplicada>(FERRAGEM_DO_OUTRO), |f| {
            f.posicao = mm(10.0);
        })?;
        Ok(())
    });
    // É de B e une uma chapa de B e a lateral de A.
    assert_eq!(r, conjunto(&[a(), b()]));
}

#[test]
fn material_alterado_afeta_os_moveis_que_o_usam() {
    let mut p = projeto();
    // MDF15: chapas e receita do armário.
    let r = afetados(&mut p, |tx| {
        tx.alterar(id::<Material>(MDF15), |m| m.revisao += 1)?;
        Ok(())
    });
    assert_eq!(r, conjunto(&[a()]));
    // Material só da chapa de B.
    let r = afetados(&mut p, |tx| {
        tx.alterar(id::<Material>(MATERIAL_DO_OUTRO), |m| m.revisao += 1)?;
        Ok(())
    });
    assert_eq!(r, conjunto(&[b()]));
    // Fita do armário (chapas e receita).
    let r = afetados(&mut p, |tx| {
        tx.alterar(id::<Material>(FITA), |m| m.revisao += 1)?;
        Ok(())
    });
    assert_eq!(r, conjunto(&[a()]));
    // Material que ninguém usa.
    let r = afetados(&mut p, |tx| {
        tx.alterar(id::<Material>(MATERIAL_SOLTO), |m| m.revisao += 1)?;
        Ok(())
    });
    assert!(r.is_empty());
}

#[test]
fn item_de_ferragem_alterado_afeta_os_moveis_que_o_usam() {
    let mut p = projeto();
    // Dobradiça: ferragens e receita do armário.
    let r = afetados(&mut p, |tx| {
        tx.alterar(id::<ItemFerragem>(DOBRADICA), |i| i.revisao += 1)?;
        Ok(())
    });
    assert_eq!(r, conjunto(&[a()]));
    // Minifix: só a ferragem de B usa, mas ela fura a lateral esquerda de A; as verificações de
    // A contam as ferragens pelas chapas dele, então A também é conferido (achado 17 da revisão).
    let r = afetados(&mut p, |tx| {
        tx.alterar(id::<ItemFerragem>(MINIFIX), |i| i.revisao += 1)?;
        Ok(())
    });
    assert_eq!(r, conjunto(&[a(), b()]));
    // Corrediça: ninguém usa.
    let r = afetados(&mut p, |tx| {
        tx.alterar(id::<ItemFerragem>(CORREDICA), |i| i.revisao += 1)?;
        Ok(())
    });
    assert!(r.is_empty());
}

#[test]
fn aviso_aceito_afeta_os_moveis_das_pecas_que_ele_cita() {
    let mut p = projeto();
    let aviso = |objetos: Vec<RefObjeto>| AvisoAceito {
        codigo: "CH015".into(),
        objetos,
        impressao: 1,
    };
    let r = afetados(&mut p, |tx| {
        tx.inserir(aviso(vec![chapa(CHAPA_DO_OUTRO)]));
        Ok(())
    });
    assert_eq!(r, conjunto(&[b()]));
    let r = afetados(&mut p, |tx| {
        tx.inserir(aviso(vec![movel(), ferragem(FERRAGEM_DO_OUTRO)]));
        Ok(())
    });
    assert_eq!(r, conjunto(&[a(), b()]));
}

#[test]
fn aviso_aceito_removido_tambem_afeta() {
    let mut p = projeto();
    let aviso_id = {
        let mut novo = None;
        p.transacao("aceitar", |tx| {
            novo = Some(tx.inserir(AvisoAceito {
                codigo: "CH015".into(),
                objetos: vec![chapa(BASE)],
                impressao: 1,
            }));
            Ok(())
        })
        .expect("aceita");
        novo.expect("inserido")
    };
    let r = afetados(&mut p, |tx| {
        tx.remover(aviso_id)?;
        Ok(())
    });
    assert_eq!(r, conjunto(&[a()]));
}

#[test]
fn o_que_nao_entra_na_verificacao_nao_afeta_ninguem() {
    let mut p = projeto();
    let r = afetados(&mut p, |tx| {
        tx.alterar(id::<Ambiente>(AMBIENTE), |amb| amb.nome = "Sala".into())?;
        tx.alterar_meta(|m| m.cliente = Some("Maria".into()));
        tx.inserir(Etiqueta {
            nome: "x".into(),
            cor: [1, 2, 3],
            visivel: true,
        });
        Ok(())
    });
    assert!(r.is_empty());
}

#[test]
fn movel_removido_nao_aparece_mas_os_que_dependiam_dele_sim() {
    let mut p = projeto();
    let r = afetados(&mut p, |tx| tx.remover_movel_em_cascata(b()));
    // B saiu; a ferragem dele unia a lateral esquerda de A.
    assert_eq!(r, conjunto(&[a()]));
}

#[test]
fn conferir_so_os_afetados_da_o_mesmo_resultado_que_conferir_tudo() {
    // Antes: o projeto sem defeito. Depois da transação, conferir só os móveis afetados e
    // trocar os achados deles dá a lista do projeto inteiro.
    let ctx = Contexto::default();
    let mut p = projeto();
    let antes = verificar_com(&p, &ctx);
    let ((), registro) = p
        .transacao("estraga a base", |tx| {
            tx.alterar(id::<Chapa>(BASE), |c| c.largura = Medida::ZERO)?;
            Ok(())
        })
        .expect("altera");
    let afetados = moveis_afetados(&p, &registro);
    let lista: Vec<Id<Movel>> = afetados.iter().copied().collect();
    let novos = verificar_moveis_com(&p, &lista, &ctx);
    let mut combinada: Vec<_> = antes
        .into_iter()
        .filter(|x| x.movel.is_none_or(|m| !afetados.contains(&m)))
        .chain(novos)
        .collect();
    combinada.sort_by(|x, y| {
        (x.movel, x.codigo, &x.objetos, &x.mensagem).cmp(&(
            y.movel,
            y.codigo,
            &y.objetos,
            &y.mensagem,
        ))
    });
    assert_eq!(combinada, verificar_com(&p, &ctx));
}

#[test]
fn item_de_cabideiro_afeta_o_movel_que_o_usa_pela_receita_e_pelos_padroes() {
    // O tubo e o suporte do cabideiro contam como itens em uso: um vão com cabideiro (receita)
    // e os itens padrão novos (`ItensPadrao`) fazem o móvel ser conferido de novo.
    const TUBO_CAB: u128 = 27;
    const SUPORTE_CAB: u128 = 28;
    let mut c = Cenario::armario();
    c.itens.insert(
        TUBO_CAB,
        item("Tubo cabideiro", "TUB30", RegraFuracao::tubo_cabideiro()),
    );
    c.itens.insert(
        SUPORTE_CAB,
        item(
            "Suporte cabideiro",
            "SUPCAB",
            RegraFuracao::suporte_cabideiro(),
        ),
    );
    c.receita().proximo_no = 91;
    c.receita().trechos[0].interior.conteudo = Conteudo::Livre(vec![Item::Cabideiro {
        no: 90,
        tubo: id(TUBO_CAB),
        suporte: Some(id(SUPORTE_CAB)),
        distancia_topo: None,
    }]);
    let mut p = c.construir();
    let r = afetados(&mut p, |tx| {
        tx.alterar(id::<ItemFerragem>(TUBO_CAB), |i| i.revisao += 1)?;
        Ok(())
    });
    assert_eq!(r, conjunto(&[a()]));
    let r = afetados(&mut p, |tx| {
        tx.alterar(id::<ItemFerragem>(SUPORTE_CAB), |i| i.revisao += 1)?;
        Ok(())
    });
    assert_eq!(r, conjunto(&[a()]));

    // Os itens padrão novos: o suporte que só o padrão cita também conta.
    let mut c = Cenario::armario();
    c.itens.insert(
        TUBO_CAB,
        item("Tubo cabideiro", "TUB30", RegraFuracao::tubo_cabideiro()),
    );
    c.receita().padrao.itens.tubo_cabideiro = Some(id(TUBO_CAB));
    let mut p = c.construir();
    let r = afetados(&mut p, |tx| {
        tx.alterar(id::<ItemFerragem>(TUBO_CAB), |i| i.revisao += 1)?;
        Ok(())
    });
    assert_eq!(r, conjunto(&[a()]));
}
