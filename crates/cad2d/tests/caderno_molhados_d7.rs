//! D7 item 6: elevações dos cômodos molhados, uma por parede do cômodo, arrumadas em linhas nas
//! pranchas (com quebra quando não cabe). A lista é configurável em `caderno.json`.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{
    OpcoesDoCaderno, PlanoDoCaderno, carregar_opcoes, comodos_molhados_padrao, e_comodo_molhado,
    gerar,
};
use modelo::TipoDaVista;

fn nomes_das_elevacoes(plano: &PlanoDoCaderno) -> Vec<String> {
    plano
        .vistas
        .iter()
        .filter(|v| matches!(v.definicao.tipo, TipoDaVista::Elevacao { .. }))
        .map(|v| v.definicao.nome.clone())
        .collect()
}

#[test]
fn uma_elevacao_por_parede_do_comodo_molhado() {
    let casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let el = nomes_das_elevacoes(&plano);
    let de = |prefixo: &str| el.iter().filter(|n| n.starts_with(prefixo)).count();
    assert_eq!(
        de("Elevação - Cozinha - "),
        4,
        "a cozinha tem 4 paredes: {el:?}"
    );
    assert_eq!(de("Elevação - Banheiro Térreo - "), 4, "{el:?}");
    assert_eq!(de("Elevação - Banheiro Superior - "), 4, "{el:?}");
    assert_eq!(el.len(), 12, "sala e dormitórios não são molhados: {el:?}");
}

#[test]
fn lista_configuravel_e_nome_sem_diferenciar_caixa_nem_acento() {
    let casa = casa_d7::montar_casa_d7();
    let opcoes = OpcoesDoCaderno {
        comodos_molhados: vec!["sala".to_owned()],
        ..OpcoesDoCaderno::default()
    };
    let el = nomes_das_elevacoes(&gerar(&casa.projeto, &opcoes));
    assert_eq!(el.len(), 4, "só a Sala, com 4 paredes: {el:?}");
    assert!(
        el.iter().all(|n| n.starts_with("Elevação - Sala - ")),
        "{el:?}"
    );

    assert!(e_comodo_molhado(
        "Área de Serviço",
        &["area de servico".to_owned()]
    ));
    assert!(e_comodo_molhado(
        "BANHEIRO TÉRREO",
        &["Banheiro".to_owned()]
    ));
    assert!(!e_comodo_molhado("Banheirinho", &["Banheiro".to_owned()]));
    assert!(!e_comodo_molhado("Sala", &[String::new()]));
}

#[test]
fn caderno_json_sem_o_campo_e_com_campo_invalido() {
    let dir = std::env::temp_dir().join(format!("caderno_molhados_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("pasta temporária");

    // Arquivo de versão anterior, sem o campo: a lista padrão, sem aviso sobre o campo.
    let antigo = dir.join("antigo.json");
    std::fs::write(&antigo, r#"{"automatico": true}"#).expect("gravar");
    let op = carregar_opcoes(&antigo).expect("ler");
    assert_eq!(op.comodos_molhados, comodos_molhados_padrao());
    assert!(
        !op.avisos_de_carga
            .iter()
            .any(|a| a.contains("comodos_molhados")),
        "{:?}",
        op.avisos_de_carga
    );

    // Campo inválido: volta ao padrão, com aviso.
    let invalido = dir.join("invalido.json");
    std::fs::write(&invalido, r#"{"comodos_molhados": 7}"#).expect("gravar");
    let op = carregar_opcoes(&invalido).expect("ler");
    assert_eq!(op.comodos_molhados, comodos_molhados_padrao());
    assert!(
        op.avisos_de_carga
            .iter()
            .any(|a| a.contains("comodos_molhados")),
        "{:?}",
        op.avisos_de_carga
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn elevacoes_saem_em_linhas_de_pranchas_e_cada_uma_em_uma_so() {
    let casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let pranchas: Vec<_> = plano
        .pranchas
        .iter()
        .filter(|p| p.nome.starts_with("Elevações dos molhados"))
        .collect();
    let mut usadas: Vec<usize> = pranchas
        .iter()
        .flat_map(|p| p.vistas_indices.iter().copied())
        .collect();
    let mut esperadas: Vec<usize> = plano
        .vistas
        .iter()
        .enumerate()
        .filter(|(_, v)| matches!(v.definicao.tipo, TipoDaVista::Elevacao { .. }))
        .map(|(i, _)| i)
        .collect();
    usadas.sort_unstable();
    esperadas.sort_unstable();
    assert_eq!(usadas, esperadas, "cada elevação em exatamente uma prancha");
    assert!(
        pranchas.iter().any(|p| p.vistas_indices.len() > 1),
        "as elevações dividem prancha em linhas"
    );
}
