//! Escala e folha automáticas do caderno (D7, PR 9a item 1): a maior escala da lista que cabe na
//! janela útil com 10 % de folga, escala comum às plantas, cortes e fachadas, e a menor folha da
//! lista em que todas as vistas cabem. Modo manual: a folha e as escalas das opções.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{
    FOLGA_DA_ESCALA_AUTOMATICA, FaixaDeEscala, FaixasDeEscala, OpcoesDoCaderno, RegraDeEscala,
    aplicar, caixa_do_documento, gerar, janela_util_da_folha,
};
use cad2d::prancha::gerar_documentos_da_vista;
use cad2d::vistas::LimitesDaVista;
use modelo::{
    Ambiente, Fase, FormatoDaPrancha, LadoReferencia, Nivel, Orientacao, Parede, PontoPlanta,
    Projeto, SerieDePapel, TipoDaVista,
};

const LISTA: [u32; 7] = [20, 25, 50, 75, 100, 200, 500];

/// Papel (mm) que a vista ocupa na escala `den`: a caixa completa do desenho gerado **nessa escala**
/// (cotas e textos crescem com a escala), dividida pelo denominador. Mede numa cópia do projeto.
fn papel_da_vista(
    projeto: &Projeto,
    id: modelo::Id<modelo::DefinicaoDeVista>,
    den: u32,
) -> Option<(f64, f64)> {
    let mut copia = projeto.clone();
    copia
        .transacao("escala de medida", |tx| {
            tx.alterar(id, |d: &mut modelo::DefinicaoDeVista| {
                d.escala = modelo::EscalaDaVista::nova(den).expect("escala da lista");
            })
        })
        .ok()?;
    let doc = gerar_documentos_da_vista(&copia, id, LimitesDaVista::default()).gerada;
    let c = caixa_do_documento(&doc)?;
    let d = f64::from(den);
    Some(((c[2] - c[0]) / d, (c[3] - c[1]) / d))
}

fn cabe(papel: (f64, f64), janela: (f64, f64)) -> bool {
    papel.0 <= FOLGA_DA_ESCALA_AUTOMATICA * janela.0
        && papel.1 <= FOLGA_DA_ESCALA_AUTOMATICA * janela.1
}

/// Casa-teste na regra "escala primeiro" (padrão; S4 da 2ª revisão do PR 142): cada vista leva a
/// maior escala da faixa do tipo dela que cabe na maior folha (A0). Faixas padrão: planta, corte,
/// fachada, cobertura e forro de 1:50 a 1:100; situação de 1:100 a 1:500. Plantas, cortes, fachadas,
/// cobertura e forro na mesma escala. A folha é a menor em que tudo cabe nessas escalas: A3.
#[test]
fn escala_e_folha_da_casa_pela_regra() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    // Avisos da casa-teste: a paginação de piso (sem módulo no modelo, R1), as cotas de vão livre que
    // não saem (R9: as paredes não batem com o contorno de alguns cômodos), as etiquetas sem lugar a
    // 1:50 (S5) e a etiqueta de cômodo reduzida depois da quebra em linhas (T2 da 3ª revisão: o
    // Banheiro Térreo a 1:50). Nenhum aviso de escala.
    assert!(
        plano.avisos.iter().all(|a| a.contains("Paginação de piso")
            || a.contains("vão livre não saiu")
            || a.contains("não coube a até 30 mm")
            || a.contains("nem quebrada em linhas")
            // PR 9b, item 4: a casa-teste não tem cliente nem endereço da obra (aviso, não pendência).
            || a.contains("não tem cliente")
            || a.contains("não tem endereço da obra")),
        "avisos inesperados: {:?}",
        plano.avisos
    );
    assert!(
        !plano
            .avisos
            .iter()
            .any(|a| a.contains("escala desceu") || a.contains("Nenhuma folha")),
        "sem aviso de escala: {:?}",
        plano.avisos
    );
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar");

    // 1. Todas as pranchas com a mesma folha: A2. R1: o carimbo de arquitetura tem 90 mm e as plantas em
    // 1:50 não cabem na A3 com a folga de 10% da escala automática acima dele (a grade reserva a altura real;
    // sem a folga, 1:50 cabe); a A2 é a menor que comporta.
    let folha = plano.pranchas[0].formato;
    assert!(
        plano.pranchas.iter().all(|p| p.formato == folha),
        "mesma folha em todas"
    );
    assert_eq!(
        folha,
        FormatoDaPrancha::Normalizado {
            serie: SerieDePapel::A2,
            orientacao: Orientacao::Paisagem,
        },
        "a menor folha que comporta as vistas nas escalas da faixa"
    );
    let janela = janela_util_da_folha(&folha);

    // 2. Cada vista cabe com 10 % de folga na escala dela, e a escala é a maior da faixa que cabe em A0.
    let faixa = |tipo: &TipoDaVista| -> (u32, u32) {
        match tipo {
            TipoDaVista::Situacao => (100, 500),
            _ => (50, 100),
        }
    };
    let maior_em_a0 = |id: modelo::Id<modelo::DefinicaoDeVista>, tipo: &TipoDaVista| -> u32 {
        let (teto, piso) = faixa(tipo);
        *LISTA
            .iter()
            .find(|&&d| {
                teto <= d
                    && d <= piso
                    && papel_da_vista(&casa.projeto, id, d)
                        .is_none_or(|p| cabe(p, janela_util_da_folha(&a0())))
            })
            .expect("alguma escala da faixa cabe em A0")
    };
    let mut comuns: Vec<(String, u32, u32)> = Vec::new();
    for (id, v) in res.vistas_criadas.iter().zip(&plano.vistas) {
        let den = casa.projeto.obter(*id).unwrap().escala.denominador();
        let papel = papel_da_vista(&casa.projeto, *id, den).expect("vista com desenho");
        let nome = v.definicao.nome.clone();
        assert!(cabe(papel, janela), "{nome} cabe na escala 1:{den}");
        let comum = matches!(
            v.definicao.tipo,
            TipoDaVista::Planta { .. }
                | TipoDaVista::PlantaDoCaderno { .. }
                | TipoDaVista::Corte { .. }
                | TipoDaVista::Fachada { .. }
                | TipoDaVista::PlantaDeForro { .. }
                | TipoDaVista::Cobertura
        );
        if comum {
            comuns.push((nome, den, maior_em_a0(*id, &v.definicao.tipo)));
        } else {
            assert_eq!(
                den,
                maior_em_a0(*id, &v.definicao.tipo),
                "{nome}: a maior escala da faixa que cabe"
            );
        }
    }
    // 3. Plantas, cortes, fachadas, cobertura e forro: uma escala só, a menor que serviu para todas.
    let comum = comuns[0].1;
    assert_eq!(comum, 50, "escala comum: a maior da faixa de planta");
    assert!(
        comuns.iter().all(|(_, den, _)| *den == comum),
        "plantas, cortes, fachadas e cobertura na mesma escala"
    );
    let mais_apertada = comuns.iter().map(|(_, _, m)| *m).max().expect("há vistas");
    assert_eq!(
        comum, mais_apertada,
        "escala comum = a menor que serviu para todas"
    );
}

/// A regra antiga (`MenorFolhaPrimeiro`, mantida por opção): a menor folha em que tudo cabe, e nela
/// a maior escala que cabe. Na casa-teste: A3, plantas em 1:75 (R1: com o carimbo de 90 mm, 1:50 não cabe
/// na A3 com a folga de 10% da escala automática) e situação em 1:75.
#[test]
fn regra_antiga_menor_folha_primeiro_continua_por_opcao() {
    let casa = casa_d7::montar_casa_d7();
    let opcoes = OpcoesDoCaderno {
        regra_de_escala: RegraDeEscala::MenorFolhaPrimeiro,
        ..OpcoesDoCaderno::default()
    };
    let plano = gerar(&casa.projeto, &opcoes);
    // R1: o carimbo de arquitetura tira a altura real dele da grade, e o 1:50 das plantas não cabe na A3 com a
    // folga da escala automática. A
    // regra antiga pega a A3 e a maior escala da lista do escritório que cabe nela: 1:75 (a lista padrão tem 75).
    // R10: com o carimbo de 90 mm, a janela da A3 perdeu 10 mm; a Planta de Situação (a que ainda cabia a
    // 1:75) desce para 1:100. As plantas, o corte e a cobertura continuam em 1:75.
    assert_eq!(plano.pranchas[0].formato, FormatoDaPrancha::A3_PAISAGEM);
    let escala = |nome: &str| {
        plano
            .vistas
            .iter()
            .find(|v| v.definicao.nome == nome)
            .map(|v| v.definicao.escala.denominador())
            .expect("vista")
    };
    assert_eq!(escala("Planta - Térreo"), 75);
    assert_eq!(escala("Corte AA"), 75);
    assert_eq!(
        escala("Planta de Cobertura"),
        75,
        "cobertura na escala comum"
    );
    assert_eq!(escala("Planta de Situação"), 100);
}

/// A escala nunca fica abaixo de 1:100 (limite padrão) enquanto A0 comporta a vista. Uma parede de
/// 200 m não cabe em A0 em 1:100 (2000 mm de papel), e em 1:200 a fachada, com as cotas, passa de
/// 1020 mm: a escala desce até a primeira que cabe (1:500), com aviso. T3 da 3ª revisão: a folha é a
/// do conjunto comum, a menor que comporta 1:500 (A2). A situação não entra nessa conta.
#[test]
fn folha_sobe_quando_a_maior_vista_nao_cabe_na_menor_escala() {
    let projeto = parede_de(200_000.0);
    let plano = gerar(&projeto, &OpcoesDoCaderno::default());
    assert_eq!(
        formato_da_vista(&plano, "Planta - Térreo"),
        a2(),
        "a planta sai na menor folha do conjunto comum"
    );
    assert_eq!(
        escala_da_vista(&plano, "Planta - Térreo"),
        500,
        "a escala desce até a primeira que cabe: em 1:200 a fachada com as cotas não cabe em A0"
    );
    assert!(
        plano.avisos.iter().any(|a| a.contains("escala desceu")),
        "aviso de escala abaixo de 1:100: {:?}",
        plano.avisos
    );
}

/// O piso da faixa é configurável: com 1:500 como piso de planta, corte, fachada e cobertura (escala
/// comum), a parede de 200 m sai em 1:500 na A0 sem aviso. Com o padrão, 1:100, sai o aviso.
#[test]
fn piso_configuravel_evita_o_aviso() {
    let projeto = parede_de(200_000.0);
    let piso_500 = FaixaDeEscala {
        teto: 50,
        piso: 500,
    };
    let opcoes = OpcoesDoCaderno {
        faixas_de_escala: FaixasDeEscala {
            planta: piso_500,
            corte: piso_500,
            fachada: piso_500,
            cobertura: piso_500,
            ..FaixasDeEscala::default()
        },
        ..OpcoesDoCaderno::default()
    };
    let plano = gerar(&projeto, &opcoes);
    // Com 1:500 no piso, o conjunto comum cabe em 1:500 e sai na menor folha que comporta (A2).
    assert_eq!(formato_da_vista(&plano, "Planta - Térreo"), a2());
    let planta = plano
        .vistas
        .iter()
        .find(|v| {
            matches!(
                v.definicao.tipo,
                TipoDaVista::Planta { .. } | TipoDaVista::PlantaDoCaderno { .. }
            )
        })
        .expect("há planta");
    assert_eq!(planta.definicao.escala.denominador(), 500);
    assert!(
        !plano.avisos.iter().any(|a| a.contains("escala desceu")),
        "sem aviso de escala: {:?}",
        plano.avisos
    );
}

/// Exemplo da revisão: uma casa de 30 m de comprimento sai em A1 a 1:50 (1:25 não cabe em A0).
#[test]
fn casa_de_30_m_sai_em_a1_a_1_50() {
    let projeto = parede_de(30_000.0);
    let plano = gerar(&projeto, &OpcoesDoCaderno::default());
    let a1 = FormatoDaPrancha::Normalizado {
        serie: SerieDePapel::A1,
        orientacao: Orientacao::Paisagem,
    };
    assert_eq!(plano.pranchas[0].formato, a1);
    let planta = plano
        .vistas
        .iter()
        .find(|v| {
            matches!(
                v.definicao.tipo,
                TipoDaVista::Planta { .. } | TipoDaVista::PlantaDoCaderno { .. }
            )
        })
        .expect("há planta");
    assert_eq!(planta.definicao.escala.denominador(), 50);
}

/// A folha A0 da lista padrão.
fn a2() -> FormatoDaPrancha {
    FormatoDaPrancha::Normalizado {
        serie: SerieDePapel::A2,
        orientacao: Orientacao::Paisagem,
    }
}

fn a0() -> FormatoDaPrancha {
    FormatoDaPrancha::Normalizado {
        serie: SerieDePapel::A0,
        orientacao: Orientacao::Paisagem,
    }
}

/// Projeto com uma parede reta de `comprimento` mm (uma vista: a planta do nível).
/// Formato da prancha que mostra a vista `nome` no plano (T3 da 3ª revisão: cada prancha tem a sua).
fn formato_da_vista(plano: &cad2d::caderno::PlanoDoCaderno, nome: &str) -> FormatoDaPrancha {
    let idx = plano
        .vistas
        .iter()
        .position(|v| v.definicao.nome == nome)
        .expect("vista");
    plano
        .pranchas
        .iter()
        .find(|pp| pp.vistas_indices == vec![idx])
        .expect("prancha da vista")
        .formato
}

/// Denominador da escala da vista `nome` no plano.
fn escala_da_vista(plano: &cad2d::caderno::PlanoDoCaderno, nome: &str) -> u32 {
    plano
        .vistas
        .iter()
        .find(|v| v.definicao.nome == nome)
        .expect("vista")
        .definicao
        .escala
        .denominador()
}

fn parede_de(comprimento: f64) -> Projeto {
    let mut projeto = Projeto::novo("Parede");
    projeto
        .transacao("parede", |tx| {
            let n = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Galpão".into(),
                pe_direito: 3000.0,
                ordem: 0,
                nivel: Some(n),
                etiquetas: vec![],
                codigo: 1,
            });
            tx.inserir(Parede {
                ambiente: amb,
                nivel: None,
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(comprimento, 0.0),
                espessura: 150.0,
                altura: 3000.0,
                lado_referencia: LadoReferencia::Centro,
                material_face_esquerda: None,
                material_face_direita: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("projeto");
    projeto
}

#[test]
fn modo_manual_usa_folha_e_escalas_das_opcoes() {
    let casa = casa_d7::montar_casa_d7();
    let a1 = FormatoDaPrancha::Normalizado {
        serie: SerieDePapel::A1,
        orientacao: Orientacao::Paisagem,
    };
    let opcoes = OpcoesDoCaderno {
        vistas: cad2d::caderno::ConfiguracaoDasVistas::todas_fixas(a1, 75, 50, 50, 100, 200),
        ..OpcoesDoCaderno::default()
    };
    let plano = gerar(&casa.projeto, &opcoes);
    assert!(
        plano.pranchas.iter().all(|p| p.formato == a1),
        "folha das opções"
    );
    // A situação vem primeiro (lista do D7): a planta é a primeira vista do tipo Planta.
    let planta = plano
        .vistas
        .iter()
        .find(|v| {
            matches!(
                v.definicao.tipo,
                TipoDaVista::Planta { .. } | TipoDaVista::PlantaDoCaderno { .. }
            )
        })
        .expect("há planta");
    assert_eq!(
        planta.definicao.escala.denominador(),
        75,
        "escala de planta das opções"
    );
    assert!(LISTA.contains(&75));
}

/// R4: quando nem a maior folha comporta a vista na menor escala, o aviso chega ao resultado da
/// aplicação e vira pendência de "vista não cabe", que recusa o PDF final.
#[test]
fn vista_que_nao_cabe_vira_aviso_e_pendencia_que_recusa_o_pdf_final() {
    let mut projeto = parede_de(600_000.0);
    let plano = gerar(&projeto, &OpcoesDoCaderno::default());
    assert!(
        plano.avisos.iter().any(|a| a.starts_with("Nenhuma folha")),
        "o plano avisa que nenhuma folha comporta: {:?}",
        plano.avisos
    );
    let resultado = aplicar(&mut projeto, &plano).expect("aplicar");
    assert_eq!(
        resultado.avisos, plano.avisos,
        "o resultado leva os avisos da geração"
    );
    let nao_cabe: Vec<_> = cad2d::caderno::pendencias(&projeto)
        .into_iter()
        .filter(|p| p.tipo == cad2d::caderno::TipoDePendencia::VistaNaoCabe)
        .collect();
    assert!(!nao_cabe.is_empty(), "a vista que não cabe é pendência");
    assert!(
        cad2d::caderno::pode_exportar_pdf_final(&projeto).is_err(),
        "com vista que não cabe o PDF final é recusado"
    );
}

/// R4 (contrário): a casa-teste não gera vista que não cabe, então não há aviso de folha nem pendência
/// dela (o aviso de paginação sem módulo, R1, continua).
#[test]
fn casa_teste_nao_tem_vista_que_nao_cabe() {
    let casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    assert!(
        plano
            .avisos
            .iter()
            .all(|a| !a.starts_with("Nenhuma folha") && !a.starts_with("Nem a maior")),
        "nenhum aviso de folha: {:?}",
        plano.avisos
    );
    assert!(
        cad2d::caderno::pendencias(&casa.projeto)
            .iter()
            .all(|p| p.tipo != cad2d::caderno::TipoDePendencia::VistaNaoCabe)
    );
}
