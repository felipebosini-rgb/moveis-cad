//! B3 do piloto simulado: o balcão do gabarito (`B1-gabarito.md`) contra números calculados à mão.
//!
//! Os números esperados foram escritos à mão a partir de `gabarito/a.json` e `gabarito/b.json`
//! (pasta do piloto simulado), com a conta em cada comentário. Nenhum valor esperado é lido do
//! programa.
//!
//! Fora de propósito, porque o gabarito não calculou por lacuna da especificação e nenhuma fonte
//! independente os confirma: fundo (costas), divisória, frentes da porta e da gaveta, laterais,
//! contrafrente e traseira da gaveta, rodapé, tambor e haste do minifix, cavilha, minifix das
//! travessas, corrediças, suporte de prateleira, puxadores, dobradiça de cima e calços.

#![allow(dead_code)]

#[path = "../../chapas/tests/comum/mod.rs"]
mod cc;

use chapas::pontos_de_partida::balcao;
use fabricacao::{PecaFabricacao, pecas_do_projeto, perfis_de_fabrica};
use modelo::{
    Conferencia, Conteudo, Item, ItemFerragem, LadoPorta, Parte, Projeto, Receita, Sentido,
    Tamanho, TipoFrente, Usinagem, Vao,
};

const DATA: &str = "2026-12-24";

/// Altura da caixa sem os pés: 720 mm digitados (com pés) − 100 mm de pés = 620 mm.
const ALTURA_DA_CAIXA: f64 = 620.0;

/// Comprimento das laterais na peça final, em mm (é a altura da caixa).
const COMPRIMENTO_DA_LATERAL: f64 = 620.0;

/// Fita de borda de 1 mm: a peça de corte perde 1 mm na borda da frente (no y) e, na porta, nas
/// duas bordas.
const FITA: f64 = 1.0;

/// Uma peça final esperada, em mm, com a quantidade.
struct PecaEsperada {
    nome: &'static str,
    comprimento: f64,
    largura: f64,
    espessura: f64,
    qtd: usize,
}

/// Um tamanho do gabarito: largura (L), profundidade (P), peças finais e y dos pinos do minifix
/// da base, medidos da frente na peça final.
struct Gabarito {
    nome: &'static str,
    largura: f64,
    profundidade: f64,
    pecas: &'static [PecaEsperada],
    pinos_y: &'static [f64],
}

/// Peças finais do pequeno (400 × 720 × 350), com a altura da caixa de 620.
///   Laterais: 620 × 350, 15 mm, uma de cada lado.
///   Base: (400 − 30) × 350 = 370 × 350, 15 mm.
///   Travessas: (400 − 30) × 80 = 370 × 80, 15 mm, uma frontal e uma traseira.
///   Prateleira: (400 − 32) × (350 − 44,25) = 368 × 305,75, 15 mm. A conta exata dá 305,75, mas o
///     motor arredonda cada medida ao décimo de mm, com a metade para longe do zero
///     (`modelo/src/medida.rs`, `arredondar_decimo`, chamada por `chapas/src/medidas.rs`): 305,75
///     vira 305,8. Diferença de 0,05 mm, dentro do que a seccionadora corta. Por isso o esperado é 305,8.
///   Fundo da gaveta: (400 − 55,4) × 300 = 344,6 × 300, 6 mm.
const PECAS_PEQUENO: [PecaEsperada; 7] = [
    PecaEsperada {
        nome: "Lateral esquerda",
        comprimento: 620.0,
        largura: 350.0,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Lateral direita",
        comprimento: 620.0,
        largura: 350.0,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Base",
        comprimento: 370.0,
        largura: 350.0,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Travessa frontal",
        comprimento: 370.0,
        largura: 80.0,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Travessa traseira",
        comprimento: 370.0,
        largura: 80.0,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Prateleira regulável",
        comprimento: 368.0,
        largura: 305.8,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Fundo de gaveta",
        comprimento: 344.6,
        largura: 300.0,
        espessura: 6.0,
        qtd: 1,
    },
];

/// Peças finais do médio (800 × 720 × 550). Mesma conta, com L = 800 e P = 550: base 770 × 550;
/// travessas 770 × 80; prateleira (800 − 32) × (550 − 44,25) = 768 × 505,75, que sai 768 × 505,8 pelo arredondamento
/// (ver `PECAS_PEQUENO`); fundo da gaveta
/// (800 − 55,4) × 500 = 744,6 × 500.
const PECAS_MEDIO: [PecaEsperada; 7] = [
    PecaEsperada {
        nome: "Lateral esquerda",
        comprimento: 620.0,
        largura: 550.0,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Lateral direita",
        comprimento: 620.0,
        largura: 550.0,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Base",
        comprimento: 770.0,
        largura: 550.0,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Travessa frontal",
        comprimento: 770.0,
        largura: 80.0,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Travessa traseira",
        comprimento: 770.0,
        largura: 80.0,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Prateleira regulável",
        comprimento: 768.0,
        largura: 505.8,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Fundo de gaveta",
        comprimento: 744.6,
        largura: 500.0,
        espessura: 6.0,
        qtd: 1,
    },
];

/// Peças finais do largo (2700 × 720 × 550). Base 2670 × 550; travessas 2670 × 80; prateleira
/// (2700 − 32) × 505,75 = 2668 × 505,75, que sai 2668 × 505,8 pelo arredondamento
/// (ver `PECAS_PEQUENO`); fundo da gaveta (2700 − 55,4) × 500 = 2644,6 × 500.
const PECAS_LARGO: [PecaEsperada; 7] = [
    PecaEsperada {
        nome: "Lateral esquerda",
        comprimento: 620.0,
        largura: 550.0,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Lateral direita",
        comprimento: 620.0,
        largura: 550.0,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Base",
        comprimento: 2670.0,
        largura: 550.0,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Travessa frontal",
        comprimento: 2670.0,
        largura: 80.0,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Travessa traseira",
        comprimento: 2670.0,
        largura: 80.0,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Prateleira regulável",
        comprimento: 2668.0,
        largura: 505.8,
        espessura: 15.0,
        qtd: 1,
    },
    PecaEsperada {
        nome: "Fundo de gaveta",
        comprimento: 2644.6,
        largura: 500.0,
        espessura: 6.0,
        qtd: 1,
    },
];

/// Os três tamanhos do gabarito. Pinos do minifix: 50 e 300 no pequeno (P = 350, 50 da frente e
/// 50 de trás); 50, 275 e 500 nos outros (P = 550, o do meio é 550 / 2).
const GABARITO: [Gabarito; 3] = [
    Gabarito {
        nome: "pequeno",
        largura: 400.0,
        profundidade: 350.0,
        pecas: &PECAS_PEQUENO,
        pinos_y: &[50.0, 300.0],
    },
    Gabarito {
        nome: "medio",
        largura: 800.0,
        profundidade: 550.0,
        pecas: &PECAS_MEDIO,
        pinos_y: &[50.0, 275.0, 500.0],
    },
    Gabarito {
        nome: "largo",
        largura: 2700.0,
        profundidade: 550.0,
        pecas: &PECAS_LARGO,
        pinos_y: &[50.0, 275.0, 500.0],
    },
];

/// Compara medidas em mm com folga de 1 µm (a menor unidade do `Medida` é o micrômetro).
fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// O projeto com a receita: numerado, ferragens conferidas e recalculado (como em
/// `receita_ate_exportacao.rs`). `None` se o recálculo recusa a receita.
fn projeto_com_receita(r: Receita) -> Option<Projeto> {
    let mut proj = cc::projeto_com(Some(r));
    proj.transacao("conferir", |tx| {
        tx.numerar_moveis_sem_numero();
        for (i, _) in cc::itens() {
            tx.alterar(i, |it: &mut ItemFerragem| {
                it.conferido_em = Some(Conferencia {
                    data: DATA.into(),
                    por: "teste".into(),
                })
            })?;
        }
        Ok(())
    })
    .expect("conferir");
    chapas::recalcular_movel(
        &mut proj,
        cc::id(cc::MOVEL),
        &mut chapas::IdsSequenciais::novo(cc::INICIO_IDS),
    )
    .ok()?;
    Some(proj)
}

/// O balcão do gabarito: `balcao` com as medidas do caso. O interior é dividido na horizontal: em
/// cima, uma parte fixa de 150 mm com um gaveteiro de uma gaveta; embaixo, o resto com a prateleira
/// regulável de `balcao`. A porta à esquerda cobre só o vão de baixo. Números de nó como em
/// `balcao_misto`: 3 o vão de baixo, 4 o de cima, 5 o gaveteiro, `proximo_no` 6.
fn balcao_do_gabarito(largura: f64, altura: f64, profundidade: f64) -> Receita {
    let m = cc::materiais_partida();
    let f = cc::ferragens_partida();
    let mut r = balcao(&m, &f);
    r.trechos[0].caixa.largura = cc::mm(largura);
    r.trechos[0].caixa.altura = cc::mm(altura);
    r.trechos[0].caixa.profundidade = cc::mm(profundidade);
    let prateleiras = std::mem::replace(
        &mut r.trechos[0].interior.conteudo,
        Conteudo::Livre(Vec::new()),
    );
    let gaveteiro = Item::Gaveteiro {
        no: 5,
        frentes: vec![Tamanho::Proporcao(1)],
        corredica: cc::id(cc::CORREDICA),
        puxador: f.puxador,
        construcao: Default::default(),
    };
    r.trechos[0].interior.conteudo = Conteudo::Dividido {
        sentido: Sentido::Horizontal,
        partes: vec![
            Parte::nova(
                Tamanho::Fixo(cc::mm(150.0)),
                Vao {
                    no: 4,
                    conteudo: Conteudo::Livre(vec![gaveteiro]),
                },
            ),
            Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: 3,
                    conteudo: prateleiras,
                },
            ),
        ],
    };
    r.trechos[0].frentes[0].cobre = vec![3];
    r.trechos[0].frentes[0].tipo = TipoFrente::Porta {
        lado: LadoPorta::Esquerda,
    };
    r.proximo_no = 6;
    r
}

/// Gera as peças do programa para um caso do gabarito.
fn pecas_do_caso(g: &Gabarito) -> Vec<PecaFabricacao> {
    let perfil = perfis_de_fabrica().remove(0);
    let proj = projeto_com_receita(balcao_do_gabarito(
        g.largura,
        ALTURA_DA_CAIXA,
        g.profundidade,
    ))
    .unwrap_or_else(|| panic!("{}: o recálculo recusou a receita", g.nome));
    pecas_do_projeto(&proj, &perfil)
}

/// Peça final da lateral (x a partir da ponta de baixo, y a partir da frente) para a peça de
/// corte. Só o y perde a fita da frente. A lateral esquerda é espelhada: o eixo x corre da ponta
/// de cima, então 7,5 vira 620 − 7,5 = 612,5.
fn pino_na_corte(x_final: f64, y_final: f64, lateral_esquerda: bool) -> (f64, f64) {
    let x = if lateral_esquerda {
        COMPRIMENTO_DA_LATERAL - x_final
    } else {
        x_final
    };
    (x, y_final - FITA)
}

/// Peça final da porta (x a partir da ponta de baixo, y a partir da borda das dobradiças) para a
/// peça de corte: a porta perde 1 mm nas duas bordas.
fn caneco_na_corte(x_final: f64, y_final: f64) -> (f64, f64) {
    (x_final - FITA, y_final - FITA)
}

/// Há um furo com este diâmetro, profundidade e posição (em coordenadas de corte, mm)?
fn tem_furo(peca: &PecaFabricacao, diametro: f64, profundidade: f64, x: f64, y: f64) -> bool {
    peca.usinagens.iter().any(|u| {
        matches!(
            u,
            Usinagem::Furo { x: fx, y: fy, diametro: d, profundidade: p, .. }
                if perto(fx.mm(), x)
                    && perto(fy.mm(), y)
                    && perto(d.mm(), diametro)
                    && perto(p.mm(), profundidade)
        )
    })
}

#[test]
fn pecas_finais_dos_tres_tamanhos() {
    for g in GABARITO {
        let pecas = pecas_do_caso(&g);
        for e in g.pecas {
            let com_nome = pecas.iter().filter(|p| p.nome == e.nome).count();
            assert_eq!(com_nome, e.qtd, "{}: quantidade de {}", g.nome, e.nome);
            let com_medidas = pecas
                .iter()
                .filter(|p| {
                    p.nome == e.nome
                        && perto(p.comprimento_final.mm(), e.comprimento)
                        && perto(p.largura_final.mm(), e.largura)
                        && perto(p.espessura.mm(), e.espessura)
                })
                .count();
            assert_eq!(
                com_medidas, e.qtd,
                "{}: {} deveria ser {} x {} x {} mm",
                g.nome, e.nome, e.comprimento, e.largura, e.espessura
            );
        }
    }
}

#[test]
fn pinos_do_minifix_da_base_nas_duas_laterais() {
    for g in GABARITO {
        let pecas = pecas_do_caso(&g);
        for (nome, esquerda) in [("Lateral esquerda", true), ("Lateral direita", false)] {
            let lateral = pecas
                .iter()
                .find(|p| p.nome == nome)
                .unwrap_or_else(|| panic!("{}: sem {nome}", g.nome));
            for &y_final in g.pinos_y {
                // Pino do minifix: x = 7,5 da ponta de baixo, y = y_final da frente.
                let (x, y) = pino_na_corte(7.5, y_final, esquerda);
                assert!(
                    tem_furo(lateral, 5.0, 11.0, x, y),
                    "{}: {nome} sem furo Ø5 × 11 em x {x}, y {y} (corte)",
                    g.nome
                );
            }
        }
    }
}

#[test]
fn caneco_de_baixo_da_porta_na_peca_final() {
    for g in GABARITO {
        let pecas = pecas_do_caso(&g);
        let porta = pecas
            .iter()
            .find(|p| p.nome == "Porta")
            .unwrap_or_else(|| panic!("{}: sem Porta", g.nome));
        // Peça final: 100 mm da ponta de baixo e 22,5 mm da borda das dobradiças. Na peça de corte,
        // 100 − 1 = 99 e 22,5 − 1 = 21,5.
        let (x, y) = caneco_na_corte(100.0, 22.5);
        assert!(
            tem_furo(porta, 35.0, 12.5, x, y),
            "{}: Porta sem caneco Ø35 × 12,5 em x {x}, y {y} (corte)",
            g.nome
        );
    }
}
