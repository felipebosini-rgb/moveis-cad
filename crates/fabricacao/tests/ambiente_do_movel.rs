//! I1: a troca do ambiente de um móvel leva a letra da etiqueta e o nome do ambiente para a lista
//! de corte. A operação do editor só troca o campo `Movel::ambiente`; o que sai aqui é o que ela
//! produz no projeto.

use fabricacao::peca::letra_do_ambiente;
use fabricacao::{escrever_lista, ferragens_do_projeto, pecas_do_projeto, perfis_de_fabrica};
use modelo::{
    Ambiente, Chapa, Fitas, Id, Material, Medida, Movel, Origem, Papel, Projeto, TipoMaterial,
    Transformacao, Veio,
};

fn mm(v: i32) -> Medida {
    Medida::de_decimos(v * 10)
}

fn ambiente(nome: &str, ordem: u32) -> Ambiente {
    Ambiente {
        codigo: 0,
        nome: nome.into(),
        pe_direito: 2700.0,
        ordem,
        nivel: None,
        etiquetas: vec![],
    }
}

#[test]
fn trocar_o_ambiente_do_movel_leva_a_letra_e_o_nome_para_a_lista_de_corte() {
    let mut projeto = Projeto::novo("Teste");
    let (cozinha, quarto, movel) = projeto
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
            let cozinha = tx.inserir(ambiente("Cozinha", 0));
            let quarto = tx.inserir(ambiente("Quarto", 1));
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
            Ok((cozinha, quarto, movel))
        })
        .expect("montar")
        .0;
    let perfil = perfis_de_fabrica().remove(0);
    let letra = |id: Id<Ambiente>| letra_do_ambiente(projeto.obter(id).expect("ambiente").codigo);
    let (letra_quarto, letra_cozinha) = (letra(quarto), letra(cozinha));
    assert_ne!(letra_quarto, letra_cozinha);

    let antes = pecas_do_projeto(&projeto, &perfil);
    assert!(!antes.is_empty());
    assert!(antes.iter().all(|p| p.nome_ambiente == "Quarto"));
    assert!(
        antes
            .iter()
            .all(|p| p.numero.starts_with(&format!("{letra_quarto}-")))
    );

    // A troca, como a operação do editor faz: só o ambiente do móvel muda, a posição fica.
    let posicao = projeto.obter(movel).expect("móvel").posicao;
    projeto
        .transacao("Mudar ambiente", |tx| {
            tx.alterar(movel, |m| m.ambiente = cozinha)?;
            Ok(())
        })
        .expect("trocar");
    assert_eq!(projeto.obter(movel).expect("móvel").posicao, posicao);

    let depois = pecas_do_projeto(&projeto, &perfil);
    assert_eq!(antes.len(), depois.len());
    assert!(depois.iter().all(|p| p.nome_ambiente == "Cozinha"));
    assert!(
        depois
            .iter()
            .all(|p| p.numero.starts_with(&format!("{letra_cozinha}-")))
    );

    let ferragens = ferragens_do_projeto(&projeto, &perfil);
    let lista =
        String::from_utf8(escrever_lista(&projeto, &perfil, &depois, &ferragens)).expect("utf-8");
    assert!(
        lista.contains("Cozinha"),
        "a lista não traz o ambiente novo"
    );
    assert!(
        !lista.contains("Quarto"),
        "a lista ainda traz o ambiente antigo"
    );
}
