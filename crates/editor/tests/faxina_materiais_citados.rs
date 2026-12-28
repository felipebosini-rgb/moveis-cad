//! Faxina e materiais citados (N1, AC-A2, OB-A12): cada tabela que cita material mantém o
//! material em uso. Antes, a Faxina só conhecia chapas, pisos, forros e móveis (receita e ajustes),
//! tentava apagar faces de parede, pilares, vigas, lajes, coberturas, esquadrias e bancadas, e a
//! validação recusava a transação inteira.

use std::collections::BTreeMap;

use editor::Sessao;
use editor::faxina::executar_faxina;
use modelo::{
    Abertura, Ambiente, BancadaVisual, Cobertura, DetalheDaEsquadria, Fase, GeometriaLivre, Id,
    LadoReferencia, Laje, Material, Movel, Nivel, ObjetoLivre, Parede, PerfilPilar, Pilar,
    PontoPlanta, Projeto, TipoAbertura, TipoDeFolha, TipoMaterial, Transformacao, Viga,
    nome_do_material_do_projeto,
};

fn material(tx: &mut modelo::Tx<'_>, codigo: &str) -> Id<Material> {
    tx.inserir(Material {
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: TipoMaterial::Outro,
        cor: Some([120, 120, 120]),
        textura: None,
        aparencia: None,
        codigos_externos: BTreeMap::new(),
    })
}

fn retangulo(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<PontoPlanta> {
    vec![
        PontoPlanta { x: x0, y: y0 },
        PontoPlanta { x: x1, y: y0 },
        PontoPlanta { x: x1, y: y1 },
        PontoPlanta { x: x0, y: y1 },
    ]
}

/// Projeto com um material em cada lugar que cita material, mais um material órfão (controle).
fn projeto_com_material_em_todo_lugar() -> (Projeto, Vec<Id<Material>>, Id<Material>) {
    let mut p = Projeto::novo("obra completa");
    let ((citados, orfao), _) = p
        .transacao("obra com material em todo lugar", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Cozinha".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: Some(nivel),
                etiquetas: vec![],
            });

            let face_esq = material(tx, "FACE-ESQ");
            let face_dir = material(tx, "FACE-DIR");
            let pilar_mat = material(tx, "PILAR");
            let viga_mat = material(tx, "VIGA");
            let laje_mat = material(tx, "LAJE");
            let cobertura_mat = material(tx, "COBERTURA");
            let esquadria_mat = material(tx, "ESQUADRIA");
            let bancada_mat = material(tx, "BANCADA");
            let orfao = material(tx, "ORFAO");
            let livre_raiz = material(tx, "LIVRE-RAIZ");
            let livre_def = material(tx, "LIVRE-DEF");

            let parede = tx.inserir(Parede {
                ambiente,
                nivel: Some(nivel),
                inicio: PontoPlanta { x: 0.0, y: 0.0 },
                fim: PontoPlanta { x: 3000.0, y: 0.0 },
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Esquerdo,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: Some(face_esq),
                material_face_direita: Some(face_dir),
            });
            tx.inserir(Abertura {
                parede,
                tipo: TipoAbertura::Porta,
                posicao: 500.0,
                largura: 800.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: None,
                fase: Fase::Existente,
                etiquetas: vec![],
                detalhe: Some(DetalheDaEsquadria {
                    folha: TipoDeFolha::Giro,
                    folhas: 1,
                    material: Some(esquadria_mat),
                    acabamento: String::new(),
                    codigo: None,
                }),
            });
            tx.inserir(Pilar {
                nome: "P1".into(),
                nivel,
                ambiente: Some(ambiente),
                material: Some(pilar_mat),
                perfil: PerfilPilar::Retangular {
                    centro: PontoPlanta::novo(1000.0, 1000.0),
                    largura: 200.0,
                    profundidade: 400.0,
                    angulo_graus: 90.0,
                },
                altura: 2700.0,
                elevacao_base: 0.0,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            tx.inserir(Viga {
                nome: "V1".into(),
                nivel,
                ambiente: Some(ambiente),
                material: Some(viga_mat),
                inicio: PontoPlanta { x: 0.0, y: 2000.0 },
                fim: PontoPlanta {
                    x: 3000.0,
                    y: 2000.0,
                },
                largura: 150.0,
                altura: 300.0,
                elevacao_base: 2400.0,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            tx.inserir(Laje {
                nome: "Laje".into(),
                nivel,
                ambiente: Some(ambiente),
                material: Some(laje_mat),
                contorno: retangulo(0.0, 0.0, 3000.0, 3000.0),
                aberturas: vec![],
                elevacao_topo: 2700.0,
                espessura: 150.0,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            tx.inserir(Cobertura {
                nivel,
                contorno: retangulo(0.0, 0.0, 3000.0, 3000.0),
                aguas: vec![],
                beiral: 300.0,
                platibanda: None,
                material: Some(cobertura_mat),
                acabamento: "Telha".into(),
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            tx.inserir(Movel {
                ambiente,
                nome: "Balcão".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                proximo_numero_peca: 1,
                bancada: Some(BancadaVisual::com_material(bancada_mat)),
            });
            // o modelo livre cita um material na tabela da raiz e outro só dentro de uma definição (o molde de
            // `crates/modelo/tests/modelo_livre.rs`): os dois são material em uso
            let texto = format!(
                r#"{{"formato":1,"materials":{{"{}":{{"color":[1.0,0.0,0.0]}}}},"definitions":{{"7":{{"name":"puxador","model":{{"materials":{{"{}":{{"color":[0.0,1.0,0.0]}}}}}}}}}}}}"#,
                nome_do_material_do_projeto(livre_raiz),
                nome_do_material_do_projeto(livre_def),
            );
            let geometria: GeometriaLivre =
                serde_json::from_str(&texto).expect("geometria de teste bem formada");
            tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Caixa livre".into(),
                posicao: Transformacao::identidade(),
                geometria,
                etiquetas: vec![],
            });

            let citados = vec![
                face_esq,
                face_dir,
                pilar_mat,
                viga_mat,
                laje_mat,
                cobertura_mat,
                esquadria_mat,
                bancada_mat,
                livre_raiz,
                livre_def,
            ];
            Ok((citados, orfao))
        })
        .expect("projeto de teste aceito");
    (p, citados, orfao)
}

#[test]
fn faxina_mantem_todo_material_citado_e_remove_so_o_orfao() {
    let (projeto, citados, orfao) = projeto_com_material_em_todo_lugar();
    let mut sessao = Sessao::com_projeto(projeto);

    let relatorio = executar_faxina(&mut sessao)
        .expect("a faxina não pode falhar num projeto com material de parede, pilar, viga, laje, cobertura, esquadria e bancada");

    for id in &citados {
        assert!(
            sessao.projeto().materiais().contem(*id),
            "a faxina removeu material em uso ({id:?})"
        );
    }
    assert!(
        !sessao.projeto().materiais().contem(orfao),
        "o material órfão de controle devia sair"
    );
    assert_eq!(relatorio.materiais_removidos, 1);
}
