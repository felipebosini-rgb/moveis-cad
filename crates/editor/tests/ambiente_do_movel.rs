//! Trocar o ambiente de um móvel (I1): `Sessao::mudar_ambiente_do_movel`.

use editor::{ErroEdicao, Sessao};
use modelo::{
    Ambiente, Chapa, Fase, Fitas, Id, LadoReferencia, Material, Medida, Movel, Origem, Papel,
    Parede, Projeto, TipoMaterial, Transformacao, Veio,
};

fn mm(v: i32) -> Medida {
    Medida::de_decimos(v * 10)
}

/// Sessão, ambiente da cozinha, ambiente do quarto, móvel e a parede (se pedida).
type Cenario = (
    Sessao,
    Id<Ambiente>,
    Id<Ambiente>,
    Id<Movel>,
    Option<Id<Parede>>,
);

/// Um projeto com cozinha (ordem 0) e quarto (ordem 1), e um guarda-roupa no quarto com uma chapa,
/// na posição (1000, 500, 300). A parede `parede` é do quarto, se `com_parede`.
fn sessao_com_cozinha_e_quarto(com_parede: bool) -> Cenario {
    let mut projeto = Projeto::novo("Teste");
    let (ids, _) = projeto
        .transacao("Montar", |tx| {
            let material = tx.inserir(Material {
                nome: "MDF".into(),
                codigo: "MDF".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: mm(18),
                    comprimento: mm(2750),
                    largura: mm(1850),
                    tem_veio: false,
                    refilo: mm(0),
                },
                cor: Some([200, 160, 110]),
                textura: None,
                aparencia: None,
            });
            let cozinha = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Cozinha".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            let quarto = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Quarto".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let movel = tx.inserir(Movel {
                proximo_numero_peca: 1,
                ambiente: quarto,
                nome: "Guarda-roupa".into(),
                posicao: Transformacao::translacao(1000.0, 500.0, 300.0),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            });
            tx.inserir(Chapa {
                numero: 0,
                movel,
                nome: None,
                origem: Origem::Manual,
                papel: Papel::Outro("Teste".into()),
                comprimento: mm(800),
                largura: mm(500),
                espessura: mm(18),
                material,
                veio: Veio::Indiferente,
                fitas: Fitas::default(),
                usinagens: vec![],
                posicao: Transformacao::identidade(),
                etiquetas: vec![],
            });
            let parede = com_parede.then(|| {
                tx.inserir(Parede {
                    ambiente: quarto,
                    nivel: None,
                    inicio: modelo::PontoPlanta::novo(0.0, 0.0),
                    fim: modelo::PontoPlanta::novo(3000.0, 0.0),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                })
            });
            Ok((cozinha, quarto, movel, parede))
        })
        .expect("montar");
    let (cozinha, quarto, movel, parede) = ids;
    (Sessao::com_projeto(projeto), cozinha, quarto, movel, parede)
}

#[test]
fn mudar_o_ambiente_troca_so_o_ambiente_e_a_posicao_fica() {
    let (mut s, cozinha, _, movel, _) = sessao_com_cozinha_e_quarto(false);
    let antes = s.projeto().obter(movel).unwrap().posicao;
    assert!(s.mudar_ambiente_do_movel(movel, cozinha).unwrap());
    let m = s.projeto().obter(movel).unwrap();
    assert_eq!(m.ambiente, cozinha);
    assert_eq!(
        m.posicao, antes,
        "a altura é relativa ao piso: a posição não muda"
    );
    assert_eq!(s.mensagem(), "Mudar ambiente de Guarda-roupa");
}

#[test]
fn desfazer_devolve_o_ambiente_antigo_num_passo_so() {
    let (mut s, cozinha, quarto, movel, _) = sessao_com_cozinha_e_quarto(false);
    let passos = s.historico().passos_desfazer();
    s.mudar_ambiente_do_movel(movel, cozinha).unwrap();
    assert_eq!(s.historico().passos_desfazer(), passos + 1);
    s.desfazer();
    assert_eq!(s.projeto().obter(movel).unwrap().ambiente, quarto);
}

#[test]
fn recusa_ambiente_que_nao_existe_sem_mexer_no_projeto() {
    let (mut s, _, quarto, movel, _) = sessao_com_cozinha_e_quarto(false);
    let passos = s.historico().passos_desfazer();
    let fantasma = Id::<Ambiente>::novo();
    assert!(matches!(
        s.mudar_ambiente_do_movel(movel, fantasma),
        Err(ErroEdicao::AmbienteInexistente)
    ));
    assert_eq!(s.projeto().obter(movel).unwrap().ambiente, quarto);
    assert_eq!(s.historico().passos_desfazer(), passos);
}

#[test]
fn o_mesmo_ambiente_nao_grava_nada() {
    let (mut s, _, quarto, movel, _) = sessao_com_cozinha_e_quarto(false);
    let passos = s.historico().passos_desfazer();
    assert!(!s.mudar_ambiente_do_movel(movel, quarto).unwrap());
    assert_eq!(s.historico().passos_desfazer(), passos);
}

#[test]
fn movel_encostado_em_parede_do_outro_ambiente_solta_o_vinculo() {
    let (mut s, cozinha, _, movel, parede) = sessao_com_cozinha_e_quarto(true);
    let parede = parede.expect("parede do quarto");
    let mut projeto = s.projeto().clone();
    projeto
        .transacao("encostar", |tx| {
            tx.alterar(movel, |m| m.encostado_em = Some(parede))?;
            Ok(())
        })
        .expect("encostar");
    s = Sessao::com_projeto(projeto);
    assert!(s.mudar_ambiente_do_movel(movel, cozinha).unwrap());
    assert_eq!(s.projeto().obter(movel).unwrap().encostado_em, None);
}
