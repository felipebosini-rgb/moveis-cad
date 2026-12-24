//! A furação das ferragens na exportação: a seção "Furação das ferragens" do resumo (quem conferiu
//! cada uma), a linha da tela com a ferragem (para o atalho "Conferir esta ferragem") e a trava
//! FB009, que só segura o que não foi conferido com a ficha técnica.

mod comum;

use std::collections::BTreeSet;

use comum::projeto_com_ferragem;
use fabricacao::sessao_de_exportacao::SessaoDeExportacao;
use fabricacao::{Perfil, exportar, perfis_de_fabrica};
use modelo::{ItemFerragem, Projeto};

const DATA: &str = "2026-12-24";

fn perfil() -> Perfil {
    perfis_de_fabrica().remove(2)
}

fn texto(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("resumo em UTF-8")
}

/// O único item de ferragem do projeto (o puxador do exemplo de `comum`).
fn unico_item(p: &Projeto) -> modelo::Id<ItemFerragem> {
    p.itens_ferragem().iter().next().expect("um item").0
}

#[test]
fn resumo_diz_quem_conferiu_a_ferragem_que_fura() {
    let p = projeto_com_ferragem(true);
    let e = exportar(&p, &perfil(), DATA, &BTreeSet::new()).expect("exporta");
    let r = texto(&e.arquivos["resumo.txt"]);
    assert!(
        r.contains(
            "Furação das ferragens: 1\n- PUX-BARRA Puxador barra: conferida em 2026-01-02 por Teste\n"
        ),
        "{r}"
    );
    // A seção vem antes de "Saídas bloqueadas".
    assert!(r.find("Furação das ferragens").unwrap() < r.find("Saídas bloqueadas").unwrap());
}

#[test]
fn resumo_diz_que_a_ferragem_nao_foi_conferida() {
    let p = projeto_com_ferragem(false);
    let e = exportar(&p, &perfil(), DATA, &BTreeSet::new()).expect("exporta");
    let r = texto(&e.arquivos["resumo.txt"]);
    assert!(
        r.contains(
            "Furação das ferragens: 1\n- PUX-BARRA Puxador barra: NÃO conferida com a ficha técnica\n"
        ),
        "{r}"
    );
}

#[test]
fn sem_ferragem_que_fura_a_secao_nao_sai() {
    let p = comum::projeto_de_uma_peca(vec![], 300.0, 200.0, 18.0);
    let e = exportar(&p, &perfil(), DATA, &BTreeSet::new()).expect("exporta");
    let r = texto(&e.arquivos["resumo.txt"]);
    assert!(!r.contains("Furação das ferragens"), "{r}");
}

#[test]
fn nome_com_quebra_de_linha_fica_em_uma_linha_so() {
    let mut p = projeto_com_ferragem(true);
    let id = unico_item(&p);
    p.transacao("nome com quebra", |tx| {
        tx.alterar(id, |i: &mut ItemFerragem| {
            i.nome = "Puxador\nbarra\u{7}longa".into();
        })?;
        Ok(())
    })
    .expect("renomear");
    let e = exportar(&p, &perfil(), DATA, &BTreeSet::new()).expect("exporta");
    let r = texto(&e.arquivos["resumo.txt"]);
    assert!(
        r.contains("- PUX-BARRA Puxador barra longa: conferida em 2026-01-02 por Teste\n"),
        "{r}"
    );
    assert!(!r.lines().any(|l| l.starts_with("barra")), "{r}");
}

#[test]
fn projeto_com_tudo_conferido_nao_tem_fb009_e_sai_com_dxf() {
    let p = projeto_com_ferragem(true);
    let e = exportar(&p, &perfil(), DATA, &BTreeSet::new()).expect("exporta");
    assert!(
        !e.verificacoes.iter().any(|v| v.codigo == "FB009"),
        "{:?}",
        e.verificacoes
    );
    assert!(e.geradas.dxf, "{:?}", e.erro_dxf);
    assert!(e.arquivos.keys().any(|n| n.starts_with("dxf/")));
}

#[test]
fn projeto_nao_conferido_tem_fb009_e_segura_o_dxf() {
    let p = projeto_com_ferragem(false);
    let e = exportar(&p, &perfil(), DATA, &BTreeSet::new()).expect("exporta");
    let fb9: Vec<_> = e
        .verificacoes
        .iter()
        .filter(|v| v.codigo == "FB009")
        .collect();
    assert_eq!(fb9.len(), 1, "{:?}", e.verificacoes);
    assert!(
        fb9[0]
            .mensagem
            .contains("Confira a furação no catálogo da empresa"),
        "{}",
        fb9[0].mensagem
    );
    assert!(!e.geradas.dxf);
}

#[test]
fn linha_da_tela_da_fb009_leva_a_ferragem() {
    let p = projeto_com_ferragem(false);
    let id = unico_item(&p);
    let mut s = SessaoDeExportacao::nova(perfil());
    s.verificar(&p);
    let linhas = s.linhas_para_tela();
    let fb9: Vec<_> = linhas.iter().filter(|l| l.codigo == "FB009").collect();
    assert_eq!(fb9.len(), 1);
    assert_eq!(fb9[0].ferragem, Some(id));
    // Os outros achados não têm ferragem.
    assert!(
        linhas
            .iter()
            .filter(|l| l.codigo != "FB009")
            .all(|l| l.ferragem.is_none())
    );
}
