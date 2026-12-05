//! Camadas e escala dos tipos de linha (etapa 3B), além dos casos C4, C5 e C7 de
//! `casos_especificacao.rs`: camada em uso, renomear leva tudo o que cita a camada, `Defpoints`,
//! nomes inválidos, a camada atual.

mod comum;

use cad2d::documento::{
    Atributo, Bloco, Camada, Documento2D, Entidade2D, Folha, Forma2D, Insercao, Janela, Linha,
    Propriedades, Texto, Vetor3D,
};
use cad2d::edicao::{
    Recusa, apagar_camada, congelar_camada, definir_camada_atual, definir_escala_tipos_linha,
    renomear_camada,
};

fn linha_em(camada: &str) -> Entidade2D {
    Entidade2D::com_propriedades(
        Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(0.0, 0.0, 0.0),
            fim: Vetor3D::novo(1.0, 0.0, 0.0),
        }),
        Propriedades {
            camada: camada.into(),
            ..Propriedades::default()
        },
    )
}

/// Camadas 0, PAREDE, PORTA, VAZIA, Defpoints; uma linha no modelo, uma num bloco, uma numa folha,
/// uma inserção com atributo na PAREDE e uma janela da folha que congela a PAREDE.
fn documento() -> Documento2D {
    let mut d = Documento2D::novo();
    d.camadas.clear();
    for n in ["0", "PAREDE", "PORTA", "VAZIA", "Defpoints"] {
        d.camadas.push(Camada::nova(n));
    }
    d.modelo.push(linha_em("PAREDE"));
    d.modelo.push(linha_em("PORTA"));
    let mut b = Bloco::novo("B1");
    b.entidades.push(linha_em("PAREDE"));
    d.blocos.push(b);
    let atributo = Atributo {
        comuns: Propriedades {
            camada: "PAREDE".into(),
            ..Propriedades::default()
        },
        texto: Texto::default(),
        etiqueta: "TAG".into(),
        opcoes: 0,
    };
    d.modelo.push(Entidade2D::com_propriedades(
        Forma2D::Insercao(Insercao {
            nome_bloco: "B1".into(),
            atributos: vec![atributo],
            ..Insercao::default()
        }),
        Propriedades {
            camada: "0".into(),
            ..Propriedades::default()
        },
    ));
    let mut f = Folha::nova("Layout1");
    f.entidades.push(linha_em("PAREDE"));
    f.entidades.push(Entidade2D::nova(Forma2D::Janela(Janela {
        largura: 10.0,
        altura: 10.0,
        camadas_congeladas: vec!["PAREDE".into(), "PORTA".into()],
        ..Janela::default()
    })));
    d.folhas.push(f);
    d
}

fn usos(d: &Documento2D, camada: &str) -> usize {
    d.listas()
        .flatten()
        .filter(|e| e.comuns.camada == camada)
        .count()
}

#[test]
fn camada_vazia_se_apaga_e_a_que_tem_entidades_nao() {
    let mut d = documento();
    let r = apagar_camada(&mut d, "vazia");
    assert!(r.mudou, "{}", r.mensagem());
    assert!(d.camada("VAZIA").is_none());
    let antes = d.clone();
    let r = apagar_camada(&mut d, "PORTA");
    assert!(
        r.recusado_por(&Recusa::CamadaEmUso {
            nome: "PORTA".into(),
            entidades: 1
        }),
        "{:?}",
        r.recusa
    );
    assert!(r.mensagem().contains('1'), "diz quantas: {}", r.mensagem());
    // A PAREDE: a linha do modelo, a do bloco, a da folha e o atributo.
    let r = apagar_camada(&mut d, "PAREDE");
    assert!(
        r.recusado_por(&Recusa::CamadaEmUso {
            nome: "PAREDE".into(),
            entidades: 4
        }),
        "{:?}",
        r.recusa
    );
    assert_eq!(d, antes);
    let r = apagar_camada(&mut d, "NAO_EXISTE");
    assert!(matches!(r.recusa, Some(Recusa::CamadaInexistente { .. })));
    assert_eq!(d, antes);
}

#[test]
fn apagar_camada_tira_a_citacao_da_janela_do_papel() {
    let mut d = documento();
    // Só a janela cita a PORTA (a linha da PORTA sai antes).
    d.modelo.retain(|e| e.comuns.camada != "PORTA");
    let r = apagar_camada(&mut d, "PORTA");
    assert!(r.mudou, "{}", r.mensagem());
    let j = d.folhas[0]
        .entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Janela(j) => Some(j),
            _ => None,
        })
        .unwrap();
    assert_eq!(j.camadas_congeladas, vec!["PAREDE".to_string()]);
    assert_eq!(r.ids_afetados.len(), 1, "a janela mudou");
}

#[test]
fn camada_atual_nao_se_apaga() {
    let mut d = documento();
    d.modelo.retain(|e| e.comuns.camada != "PORTA");
    assert!(definir_camada_atual(&mut d, "PORTA").mudou);
    let antes = d.clone();
    let r = apagar_camada(&mut d, "PORTA");
    assert!(
        matches!(r.recusa, Some(Recusa::CamadaAtual { .. })),
        "{:?}",
        r.recusa
    );
    assert_eq!(d, antes);
}

#[test]
fn defpoints_e_do_programa() {
    let mut d = documento();
    let antes = d.clone();
    let r = apagar_camada(&mut d, "defpoints");
    assert!(r.recusado_por(&Recusa::CamadaReservada), "{:?}", r.recusa);
    let r = renomear_camada(&mut d, "Defpoints", "Outra");
    assert!(r.recusado_por(&Recusa::CamadaReservada), "{:?}", r.recusa);
    assert_eq!(d, antes);
}

#[test]
fn renomear_leva_tudo_o_que_cita_a_camada() {
    let mut d = documento();
    let k = d.camadas.iter().position(|c| c.nome == "PAREDE").unwrap();
    assert!(definir_camada_atual(&mut d, "PAREDE").mudou);
    let r = renomear_camada(&mut d, "parede", "  ALVENARIA ");
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(
        d.camadas[k].nome, "ALVENARIA",
        "no mesmo lugar da tabela, sem os espaços"
    );
    assert_eq!(usos(&d, "PAREDE"), 0);
    assert_eq!(usos(&d, "ALVENARIA"), 3, "modelo, bloco e folha");
    let atributo = d.modelo.iter().find_map(|e| match &e.forma {
        Forma2D::Insercao(i) => Some(&i.atributos[0]),
        _ => None,
    });
    assert_eq!(atributo.unwrap().comuns.camada, "ALVENARIA", "o atributo");
    assert_eq!(
        d.camada_atual.as_deref(),
        Some("ALVENARIA"),
        "a camada atual acompanha"
    );
    assert_eq!(d.nome_da_camada_atual(), "ALVENARIA");
    let j = d.folhas[0]
        .entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Janela(j) => Some(j),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        j.camadas_congeladas,
        vec!["ALVENARIA".to_string(), "PORTA".to_string()],
        "a janela do papel"
    );
    assert_eq!(
        r.ids_afetados.len(),
        5,
        "as 3 linhas, a inserção (atributo) e a janela"
    );
    // O documento continua gravável e volta igual.
    let v = comum::volta(&d).documento;
    assert!(v.camada("ALVENARIA").is_some());
    assert!(v.camada("PAREDE").is_none());
}

#[test]
fn renomear_recusa_nome_ruim_repetido_e_igual() {
    let mut d = documento();
    let antes = d.clone();
    for ruim in [
        "", "   ", "A<B", "A/B", "A\\B", "A\"B", "A:B", "A;B", "A?B", "A*B", "A|B", "A=B", "A`B",
        "A\nB",
    ] {
        let r = renomear_camada(&mut d, "PORTA", ruim);
        assert!(
            r.recusado_por(&Recusa::NomeDeCamadaInvalido),
            "{ruim:?}: {:?}",
            r.recusa
        );
    }
    let r = renomear_camada(&mut d, "PORTA", "parede");
    assert!(
        matches!(r.recusa, Some(Recusa::NomeDeCamadaJaExiste { .. })),
        "{:?}",
        r.recusa
    );
    let r = renomear_camada(&mut d, "PORTA", "PORTA");
    assert!(r.recusado_por(&Recusa::NadaMudou));
    let r = renomear_camada(&mut d, "NAO_EXISTE", "X");
    assert!(matches!(r.recusa, Some(Recusa::CamadaInexistente { .. })));
    assert_eq!(d, antes, "nada mudou");
    // Só as maiúsculas da própria camada: vale.
    let r = renomear_camada(&mut d, "PORTA", "Porta");
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(usos(&d, "Porta"), 1);
}

#[test]
fn congelar_e_descongelar() {
    let mut d = documento();
    assert!(congelar_camada(&mut d, "porta", true).mudou);
    assert!(d.camada("PORTA").unwrap().congelada);
    let r = congelar_camada(&mut d, "PORTA", true);
    assert!(r.recusado_por(&Recusa::NadaMudou), "já congelada");
    assert!(congelar_camada(&mut d, "PORTA", false).mudou);
    assert!(!d.camada("PORTA").unwrap().congelada);
    let r = congelar_camada(&mut d, "NAO_EXISTE", true);
    assert!(matches!(r.recusa, Some(Recusa::CamadaInexistente { .. })));
    // Descongelar a atual (que nunca está congelada) não muda nada.
    let r = congelar_camada(&mut d, "0", false);
    assert!(r.recusado_por(&Recusa::NadaMudou));
}

#[test]
fn camada_atual_volta_a_zero_e_nao_aceita_camada_que_nao_existe() {
    let mut d = documento();
    assert_eq!(d.camada_atual, None);
    assert!(definir_camada_atual(&mut d, "porta").mudou);
    assert_eq!(d.camada_atual.as_deref(), Some("PORTA"), "o nome da tabela");
    let r = definir_camada_atual(&mut d, "PORTA");
    assert!(r.recusado_por(&Recusa::NadaMudou));
    assert!(definir_camada_atual(&mut d, "0").mudou);
    assert_eq!(d.camada_atual, None, "a 0 é o padrão e não se grava");
    let antes = d.clone();
    let r = definir_camada_atual(&mut d, "NAO_EXISTE");
    assert!(matches!(r.recusa, Some(Recusa::CamadaInexistente { .. })));
    assert_eq!(d, antes);
}

#[test]
fn escala_dos_tipos_de_linha_nos_arquivos_de_referencia() {
    let mut d = comum::doc("autocad-2020-cad16-antes-r2018.dxf");
    let original = d.escala_tipos_linha;
    assert!(original > 0.0);
    assert!(definir_escala_tipos_linha(&mut d, original * 2.0).mudou);
    assert_eq!(d.escala_tipos_linha, original * 2.0);
    let v = comum::volta(&d).documento;
    assert_eq!(v.escala_tipos_linha, original * 2.0);
    assert!(!definir_escala_tipos_linha(&mut d, -original).mudou);
    assert_eq!(d.escala_tipos_linha, original * 2.0);
}
