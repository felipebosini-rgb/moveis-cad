//! Projeto de demonstração: um balcão e um aéreo gerados pelo motor de chapas. Serve de
//! ponto de partida do programa enquanto o pacote `arquivo` não chega, e para os testes.

use chapas::pontos_de_partida::{FerragensPartida, MateriaisPartida, aereo, balcao};
use chapas::{IdsAleatorios, recalcular_movel};
use modelo::{Ambiente, Id, Material, Medida, Movel, Projeto, TipoMaterial, Transformacao};

fn material_chapa(nome: &str, codigo: &str, espessura_mm: i32, cor: [u8; 3]) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: false,
            refilo: Medida::de_decimos(0),
        },
        cor: Some(cor),
        textura: None,
        aparencia: None,
    }
}

/// Um ambiente com um balcão (à esquerda) e um aéreo (à direita, no alto), com as chapas já
/// geradas.
///
/// # Panics
///
/// Só se o motor de chapas recusar os pontos de partida, o que os testes do pacote `chapas`
/// descartam.
pub fn projeto_de_exemplo() -> Projeto {
    let mut projeto = Projeto::novo("Cozinha de exemplo");
    let (mdf, fundo, frente, ambiente) = {
        let ((mdf, fundo, frente, ambiente), _) = projeto
            .transacao("Preparar exemplo", |tx| {
                let mdf = tx.inserir(material_chapa(
                    "MDF Branco 18",
                    "MDF-B18",
                    18,
                    [236, 232, 224],
                ));
                let fundo = tx.inserir(material_chapa(
                    "MDF Branco 6",
                    "MDF-B06",
                    6,
                    [225, 222, 215],
                ));
                let frente = tx.inserir(material_chapa(
                    "MDF Madeirado 18",
                    "MDF-M18",
                    18,
                    [196, 152, 104],
                ));
                let ambiente = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Cozinha".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                Ok((mdf, fundo, frente, ambiente))
            })
            .expect("preparar o exemplo");
        (mdf, fundo, frente, ambiente)
    };
    let materiais = MateriaisPartida {
        caixa: mdf,
        fundo,
        frente,
        fita_caixa: None,
        fita_frente: None,
    };
    let ferragens = FerragensPartida::default();
    let mut ids = IdsAleatorios;
    let moveis: [(&str, modelo::Receita, f64, f64); 2] = [
        ("Balcão", balcao(&materiais, &ferragens), 0.0, 0.0),
        ("Aéreo", aereo(&materiais, &ferragens), 900.0, 1500.0),
    ];
    for (nome, receita, x, z) in moveis {
        let (movel, _): (Id<Movel>, _) = projeto
            .transacao(&format!("Inserir {nome}"), |tx| {
                Ok(tx.inserir_movel(Movel {
                    proximo_numero_peca: 1,
                    ambiente,
                    nome: nome.into(),
                    posicao: Transformacao::translacao(x, 0.0, z),
                    receita: Some(receita),
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                }))
            })
            .expect("inserir móvel");
        recalcular_movel(&mut projeto, movel, &mut ids).expect("gerar as chapas do exemplo");
    }
    projeto
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn exemplo_tem_moveis_e_chapas() {
        let p = projeto_de_exemplo();
        assert_eq!(p.moveis().len(), 2);
        assert!(p.chapas().len() >= 15, "{} chapas", p.chapas().len());
        p.validar().unwrap();
    }
}
