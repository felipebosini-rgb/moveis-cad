//! Casos do interior achados pelas propriedades.

mod comum;

use chapas::CodigoPendencia;
use chapas::geometria::caixa_envolvente;
use comum::*;
use modelo::*;

/// Frente embutida: a divisória horizontal e as prateleiras ficam atrás dela.
#[test]
fn embutida_recua_o_interior() {
    let mut r = chapas::pontos_de_partida::balcao(&materiais_partida(), &ferragens_partida());
    r.trechos[0].interior = Vao {
        no: 0,
        conteudo: Conteudo::Dividido {
            sentido: Sentido::Horizontal,
            partes: vec![
                Parte::nova(
                    Tamanho::Proporcao(1),
                    Vao {
                        no: 1,
                        conteudo: Conteudo::Livre(vec![]),
                    },
                ),
                Parte::nova(
                    Tamanho::Proporcao(1),
                    Vao {
                        no: 2,
                        conteudo: Conteudo::Livre(vec![Item::PrateleiraFixa {
                            no: 3,
                            altura: Tamanho::Proporcao(1),
                        }]),
                    },
                ),
            ],
        },
    };
    r.trechos[0].frentes = vec![Frente {
        ligacao: None,
        no: 4,
        cobre: vec![1, 2],
        tipo: TipoFrente::Porta {
            lado: LadoPorta::Esquerda,
        },
        sobreposicao: Sobreposicao::Embutida,
        dobradica: Some(id(DOBRADICA_EMBUTIDA)),
        puxador: Some(id(PUXADOR)),
        pistao: None,
        correr: None,
    }];
    r.proximo_no = 5;
    let g = gerar_simples(&r, &[]);
    let y0 = |p: Papel| caixa_envolvente(chapa(&g, p, 0)).unwrap().min[1];
    assert_eq!(y0(Papel::Porta), mm(0.0));
    assert_eq!(y0(Papel::Divisoria), mm(18.0));
    assert_eq!(y0(Papel::PrateleiraFixa), mm(20.0));
    // Sem a frente, a divisória vem até a frente da caixa.
    r.trechos[0].frentes.clear();
    let g = gerar_simples(&r, &[]);
    assert_eq!(
        caixa_envolvente(chapa(&g, Papel::Divisoria, 0))
            .unwrap()
            .min[1],
        mm(0.0)
    );
}

/// Vão estreito demais: nem prateleira regulável nem gaveta, só pendência.
#[test]
fn vao_estreito_vira_pendencia() {
    let mut r = chapas::pontos_de_partida::balcao(&materiais_partida(), &ferragens_partida());
    r.trechos[0].caixa.largura = mm(448.7);
    r.trechos[0].interior = Vao {
        no: 0,
        conteudo: Conteudo::Dividido {
            sentido: Sentido::Vertical,
            partes: vec![
                Parte::nova(
                    Tamanho::Fixo(mm(348.4)),
                    Vao {
                        no: 1,
                        conteudo: Conteudo::Livre(vec![]),
                    },
                ),
                Parte::nova(
                    Tamanho::Proporcao(1),
                    Vao {
                        no: 2,
                        conteudo: Conteudo::Livre(vec![Item::Gaveteiro {
                            no: 3,
                            frentes: vec![Tamanho::Proporcao(1)],
                            corredica: id(CORREDICA),
                            puxador: None,
                            construcao: Default::default(),
                        }]),
                    },
                ),
            ],
        },
    };
    r.trechos[0].frentes.clear();
    r.proximo_no = 4;
    let g = gerar_simples(&r, &[]);
    assert!(
        g.chapas
            .iter()
            .all(|c| c.chapa.papel != Papel::LateralGaveta)
    );
    assert!(
        g.pendencias
            .iter()
            .any(|p| p.codigo == CodigoPendencia::MedidaImpossivel)
    );

    r.trechos[0].interior = Vao {
        no: 0,
        conteudo: Conteudo::Dividido {
            sentido: Sentido::Vertical,
            partes: vec![
                Parte::nova(
                    Tamanho::Fixo(mm(402.0)),
                    Vao {
                        no: 1,
                        conteudo: Conteudo::Livre(vec![]),
                    },
                ),
                Parte::nova(
                    Tamanho::Proporcao(1),
                    Vao {
                        no: 2,
                        conteudo: Conteudo::Livre(vec![Item::PrateleirasRegulaveis {
                            no: 3,
                            quantidade: 1,
                            recuo: mm(20.0),
                        }]),
                    },
                ),
            ],
        },
    };
    let g = gerar_simples(&r, &[]);
    assert!(
        g.chapas
            .iter()
            .all(|c| c.chapa.papel != Papel::PrateleiraRegulavel)
    );
    assert!(
        g.pendencias
            .iter()
            .any(|p| p.codigo == CodigoPendencia::MedidaImpossivel)
    );
}
