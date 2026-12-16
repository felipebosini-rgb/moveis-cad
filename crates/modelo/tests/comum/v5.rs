//! O exemplo da versão 5 do formato: o [`exemplo_completo`] (que já cobre o balcão sem fundo, o
//! pistão da frente basculante e a folga de encaixe, da v5) mais o que a v4 trouxe (CAD 2D, etapa
//! 6A): vistas nomeadas, pranchas, carimbo, janelas com vista (uma solta e uma travada) e o
//! desenho livre de uma vista. É o que fica gravado em `tests/dados/projeto-v5.json`.
//!
//! O exemplo nasce de **um registro** ([`registro_v5`]): o que criar tudo isso faz, aplicado ao
//! [`exemplo_completo`]. O segundo registro ([`registro_v5_edicao`]) edita o exemplo (renomeia
//! e troca a escala de uma vista, mexe e trava uma janela, muda o carimbo e apaga uma vista em
//! cascata).

use modelo::*;

use super::completo::exemplo_completo;
use super::*;

pub const VISTA_PLANTA: u128 = 0x400;
pub const VISTA_ELEVACAO: u128 = 0x401;
pub const VISTA_CORTE: u128 = 0x402;
pub const VISTA_DETALHE: u128 = 0x403;
pub const VISTA_INEXISTENTE: u128 = 0x4ff;
pub const PRANCHA_A3: u128 = 0x410;
pub const PRANCHA_PERSONALIZADA: u128 = 0x411;
pub const DESENHO_DA_VISTA: u128 = 0x420;
pub const DESENHO_DA_PRANCHA: u128 = 0x421;
pub const DESENHO_DA_PRANCHA_2: u128 = 0x422;
pub const JANELA_PLANTA: u128 = 0x430;
pub const JANELA_ELEVACAO: u128 = 0x431;
pub const JANELA_SOLTA: u128 = 0x432;
pub const COTA_DA_VISTA: u128 = 0x440;

fn janela(
    n: u128,
    numero: i32,
    centro: (f64, f64),
    tamanho: (f64, f64),
    vista: Option<Id<DefinicaoDeVista>>,
    altura_vista: f64,
) -> Entidade2D {
    let mut e = Entidade2D::nova(Forma2D::Janela(Janela {
        centro: Vetor3D::novo(centro.0, centro.1, 0.0),
        largura: tamanho.0,
        altura: tamanho.1,
        numero,
        altura_vista,
        vista,
        ..Janela::default()
    }));
    e.id = id(n);
    e
}

/// O registro que leva o [`exemplo_completo`] ao exemplo da versão 5.
pub fn registro_v5() -> Registro {
    exemplo_e_registro().1
}

/// O exemplo da versão 5.
pub fn exemplo_v5() -> Projeto {
    exemplo_e_registro().0
}

fn exemplo_e_registro() -> (Projeto, Registro) {
    let mut p = exemplo_completo();
    let ((), r) = p
        .transacao("criar vistas e pranchas", |tx| {
            tx.alterar_meta(|m| {
                m.endereco = Some("Rua das Flores, 100, ap. 101".into());
                m.responsavel = Some("Eng. Fulana de Tal, CREA 12345".into());
            });
            tx.inserir_com_id(
                id(VISTA_PLANTA),
                DefinicaoDeVista::nova(
                    "Planta baixa",
                    EscalaDaVista::PADRAO,
                    TipoDaVista::Planta {
                        escopo: EscopoDaVista::Nivel { nivel: None },
                    },
                ),
            )?;
            tx.inserir_com_id(
                id(VISTA_ELEVACAO),
                DefinicaoDeVista::nova(
                    "Elevação parede sul",
                    EscalaDaVista::nova(25).unwrap(),
                    TipoDaVista::Elevacao {
                        parede: id(PAREDE),
                        olhando_para: DirecaoCardeal::Sul,
                    },
                ),
            )?;
            tx.inserir_com_id(
                id(VISTA_CORTE),
                DefinicaoDeVista::nova(
                    "Corte A-A",
                    EscalaDaVista::nova(20).unwrap(),
                    TipoDaVista::Corte {
                        escopo: EscopoDaVista::Ambiente {
                            ambiente: id(COZINHA),
                        },
                        de: PontoPlanta::novo(0.0, 1500.0),
                        ate: PontoPlanta::novo(4000.0, 1500.0),
                        olhar: LadoDoOlhar::ParaEsquerda,
                    },
                ),
            )?;
            tx.inserir_com_id(
                id(VISTA_DETALHE),
                DefinicaoDeVista::nova(
                    "Detalhe do balcão",
                    EscalaDaVista::nova(10).unwrap(),
                    TipoDaVista::Detalhe { movel: id(BALCAO) },
                ),
            )?;
            // O desenho livre da elevação: só uma cota à mão, presa à vista.
            let mut documento = Documento2D::novo();
            let mut cota = Entidade2D::nova(Forma2D::Texto(Texto {
                valor: "Altura 2600".into(),
                ..Texto::default()
            }));
            cota.id = id(COTA_DA_VISTA);
            documento.modelo.push(cota);
            tx.inserir_com_id(
                id(DESENHO_DA_VISTA),
                Desenho2D {
                    dono: DonoDesenho::Vista {
                        vista: id(VISTA_ELEVACAO),
                    },
                    nome: "Elevação parede sul".into(),
                    documento,
                    origem: modelo::OrigemDesenho::Livre,
                },
            )?;

            // Prancha A3 paisagem: planta 1:50 e elevação 1:25, mais uma janela que aponta para
            // uma vista que não existe (permitido) e está travada.
            let mut prancha = Prancha::nova("Cozinha", 1, FormatoDaPrancha::A3_PAISAGEM);
            prancha.carimbo.revisao = "R01".into();
            prancha.carimbo.data = Some("2026-12-07".into());
            prancha
                .carimbo
                .campos
                .insert("DESENHISTA".into(), "Beltrano".into());
            prancha.carimbo.campos.insert(
                "OBSERVACOES".into(),
                "Medidas conferidas.\nVer detalhe.".into(),
            );
            prancha.tabela_de_penas = Some("padrao-axiordos".into());
            tx.inserir_com_id(id(PRANCHA_A3), prancha.clone())?;
            let mut documento = prancha.documento_inicial();
            documento.folhas[0].entidades.push(janela(
                JANELA_PLANTA,
                2,
                (130.0, 150.0),
                (200.0, 200.0),
                Some(id(VISTA_PLANTA)),
                10_000.0,
            ));
            documento.folhas[0].entidades.push(janela(
                JANELA_ELEVACAO,
                3,
                (320.0, 150.0),
                (100.0, 200.0),
                Some(id(VISTA_ELEVACAO)),
                5_000.0,
            ));
            let mut solta = janela(
                JANELA_SOLTA,
                4,
                (320.0, 40.0),
                (100.0, 50.0),
                Some(id(VISTA_INEXISTENTE)),
                1_000.0,
            );
            if let Forma2D::Janela(j) = &mut solta.forma {
                j.travada = true;
            }
            documento.folhas[0].entidades.push(solta);
            tx.inserir_com_id(
                id(DESENHO_DA_PRANCHA),
                Desenho2D {
                    dono: DonoDesenho::Prancha {
                        prancha: id(PRANCHA_A3),
                    },
                    nome: "Cozinha".into(),
                    documento,
                    origem: modelo::OrigemDesenho::Livre,
                },
            )?;

            // Prancha personalizada, margens à mão, carimbo da empresa, sem desenho ainda.
            let mut p2 = Prancha::nova(
                "Detalhes",
                2,
                FormatoDaPrancha::Personalizado {
                    largura: 600.0,
                    altura: 450.5,
                },
            );
            p2.margens = MargensDaPrancha {
                esquerda: 25.0,
                direita: 5.5,
                superior: 5.5,
                inferior: 12.0,
            };
            p2.carimbo.modelo = ModeloDoCarimbo::Bloco {
                nome: "CARIMBO-EMPRESA".into(),
            };
            tx.inserir_com_id(id(PRANCHA_PERSONALIZADA), p2)?;
            Ok(())
        })
        .expect("o exemplo v5 monta");
    (p, r)
}

/// Um segundo registro, sobre o [`exemplo_v5`]: edita e apaga.
pub fn registro_v5_edicao() -> Registro {
    let mut p = exemplo_v5();
    let ((), r) = p
        .transacao("editar vistas e pranchas", |tx| {
            tx.alterar(id::<DefinicaoDeVista>(VISTA_PLANTA), |v| {
                v.nome = "Planta baixa (layout)".into();
                v.escala = EscalaDaVista::nova(100).unwrap();
            })?;
            tx.alterar(id::<Prancha>(PRANCHA_A3), |pr| {
                pr.formato = FormatoDaPrancha::Normalizado {
                    serie: SerieDePapel::A2,
                    orientacao: Orientacao::Retrato,
                };
                pr.margens = MargensDaPrancha::nbr_10068(&pr.formato);
                pr.carimbo.revisao = "R02".into();
                pr.carimbo.campos.remove("DESENHISTA");
            })?;
            tx.alterar(id::<Desenho2D>(DESENHO_DA_PRANCHA), |d| {
                for e in &mut d.documento.folhas[0].entidades {
                    if let Forma2D::Janela(j) = &mut e.forma {
                        if e.id == id(JANELA_PLANTA) {
                            j.centro.x += 10.0;
                            j.travada = true;
                        } else if e.id == id(JANELA_SOLTA) {
                            j.vista = Some(id(VISTA_ELEVACAO));
                            j.travada = false;
                        }
                    }
                }
            })?;
            // Apaga a vista de corte e a do detalhe (esta nunca teve desenho livre).
            tx.remover_vista_em_cascata(id(VISTA_CORTE))?;
            // E a elevação, com o desenho livre dela; as janelas que a mostram ficam.
            tx.remover_vista_em_cascata(id(VISTA_ELEVACAO))?;
            tx.remover_prancha_em_cascata(id(PRANCHA_PERSONALIZADA))?;
            Ok(())
        })
        .expect("a edição do exemplo v5 funciona");
    r
}
