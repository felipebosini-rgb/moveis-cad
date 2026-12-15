//! Escala e folha automáticas do caderno (D7, PR 9a item 1): a maior escala da lista que cabe na
//! janela útil com 10 % de folga, escala comum às plantas, cortes e fachadas, e a menor folha da
//! lista em que todas as vistas cabem. Modo manual: a folha e as escalas das opções.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{
    FOLGA_DA_ESCALA_AUTOMATICA, OpcoesDoCaderno, aplicar, caixa_do_documento, gerar,
    janela_util_da_folha,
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

#[test]
fn escala_e_folha_da_casa_pela_regra() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    // Só o aviso de paginação de piso (sem módulo no modelo, R1).
    assert!(
        plano.avisos.iter().all(|a| a.contains("Paginação de piso")),
        "sem aviso além da paginação de piso: {:?}",
        plano.avisos
    );
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar");

    // 1. Todas as pranchas com a mesma folha, e a menor da lista (A3 paisagem) porque a casa cabe nela.
    let folha = plano.pranchas[0].formato;
    assert!(
        plano.pranchas.iter().all(|p| p.formato == folha),
        "mesma folha em todas"
    );
    assert_eq!(folha, FormatoDaPrancha::A3_PAISAGEM);
    let janela = janela_util_da_folha(&folha);

    // 2. Maior escala que cabe, por vista (a primeira da lista, de cima para baixo, que cabe).
    let maxima_individual = |id: modelo::Id<modelo::DefinicaoDeVista>| -> u32 {
        *LISTA
            .iter()
            .find(|&&d| papel_da_vista(&casa.projeto, id, d).is_none_or(|p| cabe(p, janela)))
            .expect("alguma escala da lista cabe")
    };
    let mut comuns: Vec<(String, u32, u32)> = Vec::new();
    let mut proprias: Vec<(String, u32, u32)> = Vec::new();
    for (id, v) in res.vistas_criadas.iter().zip(&plano.vistas) {
        let den = casa.projeto.obter(*id).unwrap().escala.denominador();
        let maxima = maxima_individual(*id);
        let nome = v.definicao.nome.clone();
        // 3. Cada vista cabe com 10 % de folga na escala dela.
        let papel = papel_da_vista(&casa.projeto, *id, den).expect("vista com desenho");
        assert!(cabe(papel, janela), "{nome} cabe na escala 1:{den}");
        let comum = matches!(
            v.definicao.tipo,
            TipoDaVista::Planta { .. } | TipoDaVista::Corte { .. } | TipoDaVista::Fachada { .. }
        );
        if comum {
            comuns.push((nome, den, maxima));
        } else {
            proprias.push((nome, den, maxima));
        }
    }
    // Fora do conjunto comum: a escala é a maior que cabe (a imediatamente acima não cabe).
    for (nome, den, maxima) in &proprias {
        assert_eq!(den, maxima, "{nome}: a escala é a maior que cabe");
    }
    // Plantas, cortes e fachadas: uma escala só, a menor que serviu para todas, ou seja, a maior
    // das máximas individuais (a vista mais apertada manda na escala comum).
    let comum = comuns[0].1;
    assert!(
        comuns.iter().all(|(_, den, _)| *den == comum),
        "plantas, cortes e fachadas na mesma escala"
    );
    let mais_apertada = comuns.iter().map(|(_, _, m)| *m).max().expect("há plantas");
    assert_eq!(
        comum, mais_apertada,
        "escala comum = a menor que serviu para todas"
    );
    assert_eq!(comum, 50, "a casa: 1:50 (a planta não cabe em 1:25)");
}

#[test]
fn folha_sobe_quando_a_maior_vista_nao_cabe_na_menor_escala() {
    // Uma parede de 200 m não cabe na A3 nem na escala 1:500 (400 mm de papel > 331 mm da janela):
    // a folha sobe para a A2, a menor da lista em que a vista cabe.
    let mut projeto = Projeto::novo("Parede longa");
    projeto
        .transacao("parede longa", |tx| {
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
                fim: PontoPlanta::novo(200_000.0, 0.0),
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
    let plano = gerar(&projeto, &OpcoesDoCaderno::default());
    let a2 = FormatoDaPrancha::Normalizado {
        serie: SerieDePapel::A2,
        orientacao: Orientacao::Paisagem,
    };
    assert_eq!(plano.pranchas[0].formato, a2, "a folha sobe para a A2");
    assert!(plano.avisos.is_empty());
    assert_eq!(
        plano.vistas[0].definicao.escala.denominador(),
        500,
        "planta em 1:500"
    );
}

#[test]
fn modo_manual_usa_folha_e_escalas_das_opcoes() {
    let casa = casa_d7::montar_casa_d7();
    let a1 = FormatoDaPrancha::Normalizado {
        serie: SerieDePapel::A1,
        orientacao: Orientacao::Paisagem,
    };
    let opcoes = OpcoesDoCaderno {
        automatico: false,
        formato: a1,
        escala_planta: 75,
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
        .find(|v| matches!(v.definicao.tipo, TipoDaVista::Planta { .. }))
        .expect("há planta");
    assert_eq!(
        planta.definicao.escala.denominador(),
        75,
        "escala de planta das opções"
    );
    assert!(LISTA.contains(&75));
}
