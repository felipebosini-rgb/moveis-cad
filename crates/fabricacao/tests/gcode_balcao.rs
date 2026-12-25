//! O balcão do gabarito até o G-code: o TEXTO de cada programa, lido como a máquina leria, corta o que
//! o gabarito calculado à mão diz.
//!
//! Os números esperados vêm de `gabarito/a.json` e `gabarito/b.json` (piloto simulado) e das regras de
//! furação da especificação (`2026-12-04-nucleo-de-chapas.md`), com a conta em cada comentário. São os
//! mesmos de `gabarito_balcao.rs`. Nada esperado é lido do programa: nem a lista de peças, nem o plano
//! de corte, nem a trajetória, nem os comentários do G-code.
//!
//! Como a prova anda:
//! 1. [`ler_programa`] lê o texto, com um leitor próprio, e devolve os movimentos de cada ferramenta.
//! 2. As peças são achadas pela forma do contorno que atravessa a chapa.
//! 3. O simulador de remoção (`comum::simulador`) corta a chapa nas janelas que interessam, e o que
//!    sobrou é comparado com o gabarito. A peça pode estar girada na chapa, nunca espelhada.
//!
//! Só a face de cima. Fora daqui, porque o G-code não faz: o verso (o rasgo e os tambores da travessa
//! traseira, os tambores da travessa frontal e da divisória, os furos da lateral da gaveta) e os furos
//! de borda (haste do minifix e cavilha), que são de bancada. Fora daqui, porque o gabarito não
//! calculou: os outros furos da face de cima (pinos das travessas e da divisória, cavilha, corrediça, calço,
//! suporte, puxador, tambor da base e caneco de cima) e a medida das outras peças (fundo, rodapé, divisória, porta, frente e
//! caixa da gaveta).

#![allow(dead_code)]

#[path = "../../chapas/tests/comum/mod.rs"]
mod cc;
#[path = "comum/simulador.rs"]
mod simulador;

use std::f64::consts::PI;

use chapas::pontos_de_partida::balcao;
use fabricacao::maquina::UsoDaFresa;
use fabricacao::maquina_no_perfil::perfil_da_maquina;
use fabricacao::perfis_da_empresa::CatalogoDePerfis;
use fabricacao::trajetoria::Movimento;
use fabricacao::{Nivel, Perfil, SaidaGcode, gcode_do_projeto, ler_arquivo_de_maquina};
use modelo::{
    Conferencia, Conteudo, Item, ItemFerragem, LadoPorta, Material, Parte, Projeto, Receita,
    Sentido, Tamanho, TipoFrente, TipoMaterial, Vao,
};
use simulador::Grade;

// ---------------------------------------------------------------------------------------------
// O gabarito, em milímetros, na peça final
// ---------------------------------------------------------------------------------------------

/// Altura da caixa: 720 digitados (com pés) − 100 de pés = 620. É o comprimento das laterais.
const ALTURA_DA_CAIXA: f64 = 620.0;
/// Fita de 1 mm na borda da frente (y = 0): a peça de corte perde 1 mm ali. A porta perde nas duas
/// bordas de cada sentido.
const FITA: f64 = 1.0;
/// Quanto a fresa de contorno passa da chapa, no cadastro da máquina genérica.
const PASSAR_DA_CHAPA: f64 = 0.5;

/// Largura do rasgo de fundo: fundo de 6 + folga de 0,5.
const LARGURA_DO_RASGO: f64 = 6.5;
const PROFUNDIDADE_DO_RASGO: f64 = 8.0;

/// Pino do minifix: Ø5 × 11, no eixo da base de 15 (7,5 da ponta de baixo da lateral).
const PINO: (f64, f64) = (5.0, 11.0);
const PINO_X: f64 = 7.5;
/// Caneco da dobradiça de baixo: Ø35 × 12,5, a 100 da ponta de baixo e 22,5 da borda das dobradiças.
const CANECO: (f64, f64) = (35.0, 12.5);
const CANECO_X: f64 = 100.0;
const CANECO_Y: f64 = 22.5;

struct Gabarito {
    nome: &'static str,
    /// Largura do balcão. Base e travessas: largura − 30. Prateleira: largura − 32. Fundo da gaveta:
    /// largura − 55,4 (duas folgas de 12,7 da corrediça e duas laterais de 15).
    largura: f64,
    profundidade: f64,
    base: f64,
    /// Comprimento e largura. A largura exata é profundidade − 44,25 e o motor arredonda ao décimo.
    prateleira: (f64, f64),
    fundo_da_gaveta: (f64, f64),
    /// Eixo do rasgo a partir da frente: profundidade − 18 (recuo) − 3,25 (meia largura), ao décimo.
    eixo_do_rasgo: f64,
    /// Pinos do minifix da base, a partir da frente: 50 das bordas, e o do meio acima de 400.
    pinos: &'static [f64],
}

const PEQUENO: Gabarito = Gabarito {
    nome: "pequeno",
    largura: 400.0,
    profundidade: 350.0,
    base: 370.0,
    prateleira: (368.0, 305.8),
    fundo_da_gaveta: (344.6, 300.0),
    eixo_do_rasgo: 328.8, // 328,75
    pinos: &[50.0, 300.0],
};
const MEDIO: Gabarito = Gabarito {
    nome: "médio",
    largura: 800.0,
    profundidade: 550.0,
    base: 770.0,
    prateleira: (768.0, 505.8),
    fundo_da_gaveta: (744.6, 500.0),
    eixo_do_rasgo: 528.8, // 528,75
    pinos: &[50.0, 275.0, 500.0],
};
const LARGO: Gabarito = Gabarito {
    nome: "largo",
    largura: 2700.0,
    profundidade: 550.0,
    base: 2670.0,
    prateleira: (2668.0, 505.8),
    fundo_da_gaveta: (2644.6, 500.0),
    eixo_do_rasgo: 528.8, // 528,75
    pinos: &[50.0, 275.0, 500.0],
};

/// Furo esperado na peça de corte: `x` ao longo do comprimento, `y` a partir da frente.
#[derive(Clone, Debug)]
struct Furo {
    x: f64,
    y: f64,
    diametro: f64,
    profundidade: f64,
}

/// O que se espera de uma peça de corte, com a face usinada para cima.
#[derive(Clone, Debug)]
struct Esperada {
    nome: &'static str,
    comprimento: f64,
    largura: f64,
    espessura: f64,
    furos: Vec<Furo>,
    /// Eixo do rasgo de fundo a partir da frente, de ponta a ponta.
    rasgo: Option<f64>,
    /// A peça não leva usinagem nenhuma: a face inteira fica intacta.
    lisa: bool,
}

/// As peças do gabarito, na medida de corte.
///
/// A lateral tem a face de dentro para cima. Olhando de dentro, com a frente embaixo (y = 0), a direita
/// tem a ponta de baixo à esquerda (x a partir de baixo). A esquerda é o espelho: a ponta de baixo fica
/// à direita, e o pino a 7,5 dela cai em 620 − 7,5 = 612,5.
fn esperadas(g: &Gabarito) -> Vec<Esperada> {
    let peca = |nome, comprimento, largura, espessura| Esperada {
        nome,
        comprimento,
        largura,
        espessura,
        furos: vec![],
        rasgo: None,
        lisa: false,
    };
    let rasgo = Some(g.eixo_do_rasgo - FITA);
    let lateral = |nome, x: f64| Esperada {
        furos: g
            .pinos
            .iter()
            .map(|y| Furo {
                x,
                y: y - FITA,
                diametro: PINO.0,
                profundidade: PINO.1,
            })
            .collect(),
        rasgo,
        ..peca(nome, ALTURA_DA_CAIXA, g.profundidade - FITA, 15.0)
    };
    vec![
        lateral("Lateral esquerda", ALTURA_DA_CAIXA - PINO_X),
        lateral("Lateral direita", PINO_X),
        Esperada {
            rasgo,
            ..peca("Base", g.base, g.profundidade - FITA, 15.0)
        },
        peca("Travessa frontal", g.base, 80.0 - FITA, 15.0),
        peca("Travessa traseira", g.base, 80.0 - FITA, 15.0),
        // Os suportes da prateleira furam as laterais, não ela.
        Esperada {
            lisa: true,
            ..peca(
                "Prateleira regulável",
                g.prateleira.0,
                g.prateleira.1 - FITA,
                15.0,
            )
        },
        // Pregado por baixo, sem fita e sem rasgo.
        Esperada {
            lisa: true,
            ..peca(
                "Fundo de gaveta",
                g.fundo_da_gaveta.0,
                g.fundo_da_gaveta.1,
                6.0,
            )
        },
    ]
}

// ---------------------------------------------------------------------------------------------
// O projeto e a máquina
// ---------------------------------------------------------------------------------------------

/// A máquina genérica com a Fresa 6 também em rasgo: sem isso nenhuma fresa de rasgo entra em 6,5 mm.
fn perfil_de_teste() -> Perfil {
    let mut arquivo =
        ler_arquivo_de_maquina(include_bytes!("dados/maquina-generica.axmaq")).expect("genérica");
    let fresa = arquivo
        .maquina
        .ferramentas
        .iter_mut()
        .find(|f| f.nome == "Fresa 6")
        .expect("Fresa 6");
    fresa.usos.push(UsoDaFresa::Rasgo);
    arquivo.exemplo_de_saida = None;
    perfil_da_maquina(&arquivo, &CatalogoDePerfis::novo(), "Máquina de teste").expect("perfil")
}

/// O balcão do gabarito, igual ao de `gabarito_balcao.rs`: em cima, 150 mm com uma gaveta; embaixo, a
/// prateleira regulável atrás de uma porta com dobradiças à esquerda.
fn receita(g: &Gabarito) -> Receita {
    let f = cc::ferragens_partida();
    let mut r = balcao(&cc::materiais_partida(), &f);
    let trecho = &mut r.trechos[0];
    trecho.caixa.largura = cc::mm(g.largura);
    trecho.caixa.altura = cc::mm(ALTURA_DA_CAIXA);
    trecho.caixa.profundidade = cc::mm(g.profundidade);
    let prateleiras = std::mem::replace(&mut trecho.interior.conteudo, Conteudo::Livre(Vec::new()));
    let gaveteiro = Item::Gaveteiro {
        no: 5,
        frentes: vec![Tamanho::Proporcao(1)],
        corredica: cc::id(cc::CORREDICA),
        puxador: f.puxador,
        construcao: Default::default(),
    };
    let vao = |no, conteudo| Vao { no, conteudo };
    trecho.interior.conteudo = Conteudo::Dividido {
        sentido: Sentido::Horizontal,
        partes: vec![
            Parte::nova(
                Tamanho::Fixo(cc::mm(150.0)),
                vao(4, Conteudo::Livre(vec![gaveteiro])),
            ),
            Parte::nova(Tamanho::Proporcao(1), vao(3, prateleiras)),
        ],
    };
    trecho.frentes[0].cobre = vec![3];
    trecho.frentes[0].tipo = TipoFrente::Porta {
        lado: LadoPorta::Esquerda,
    };
    r.proximo_no = 6;
    r
}

/// O projeto calculado, com as ferragens conferidas. `frente_com_veio` é o do catálogo de teste; sem
/// ele, porta e frente de gaveta podem girar na chapa.
fn projeto(g: &Gabarito, frente_com_veio: bool) -> Projeto {
    let mut proj = cc::projeto_com(Some(receita(g)));
    proj.transacao("conferir", |tx| {
        tx.numerar_moveis_sem_numero();
        for (i, _) in cc::itens() {
            tx.alterar(i, |it: &mut ItemFerragem| {
                it.conferido_em = Some(Conferencia {
                    data: "2026-12-24".into(),
                    por: "teste".into(),
                })
            })?;
        }
        tx.alterar(cc::id(cc::MDF18), |m: &mut Material| {
            if let TipoMaterial::Chapa { tem_veio, .. } = &mut m.tipo {
                *tem_veio = frente_com_veio;
            }
        })?;
        Ok(())
    })
    .expect("conferir");
    chapas::recalcular_movel(
        &mut proj,
        cc::id(cc::MOVEL),
        &mut chapas::IdsSequenciais::novo(cc::INICIO_IDS),
    )
    .unwrap_or_else(|e| panic!("{}: o recálculo recusou: {e:?}", g.nome));
    proj
}

/// Os textos dos programas, um por chapa.
fn textos(g: &Gabarito, frente_com_veio: bool) -> Vec<String> {
    let SaidaGcode {
        arquivos,
        verificacoes,
        ..
    } = gcode_do_projeto(&projeto(g, frente_com_veio), &perfil_de_teste());
    let erros: Vec<_> = verificacoes
        .iter()
        .filter(|v| v.nivel == Nivel::Erro)
        .collect();
    assert!(erros.is_empty(), "{}: {erros:?}", g.nome);
    assert!(!arquivos.is_empty(), "{}: nenhum programa", g.nome);
    arquivos
        .into_values()
        .map(|b| String::from_utf8(b).expect("texto"))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// O leitor do texto
// ---------------------------------------------------------------------------------------------

/// O diâmetro (mm) de cada T no magazine da máquina de teste (`maquina-generica.axmaq`).
fn diametro_da_ferramenta(t: u32) -> f64 {
    match t {
        1 => 6.0,
        2 => 8.0,
        3 => 5.0,
        4 => 12.0,
        5 => 8.0,
        _ => panic!("T{t} não está no magazine"),
    }
}

/// Um movimento lido, com o ponto de onde a ferramenta vem e o diâmetro dela, em micrômetros.
#[derive(Clone, Copy, Debug)]
struct Passo {
    de: (i64, i64, i64),
    movimento: Movimento,
    diametro: i64,
}

impl Passo {
    fn ate(&self) -> (i64, i64, i64) {
        match self.movimento {
            Movimento::Rapido { x, y, z }
            | Movimento::Corte { x, y, z, .. }
            | Movimento::Arco { x, y, z, .. } => (x, y, z),
        }
    }

    fn rapido(&self) -> bool {
        matches!(self.movimento, Movimento::Rapido { .. })
    }

    /// (x0, y0, x1, y1) por onde o centro passa. No arco, o círculo inteiro.
    fn caixa(&self) -> [i64; 4] {
        let (a, b) = (self.de, self.ate());
        if let Movimento::Arco { cx, cy, .. } = self.movimento {
            let r = ((a.0 - cx) as f64).hypot((a.1 - cy) as f64).ceil() as i64;
            return [cx - r, cy - r, cx + r, cy + r];
        }
        [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]
    }
}

/// Lê o programa linha a linha, com os modos que ele liga. Palavra ou modo que não conhece derruba o
/// teste: nada passa sem ser entendido. Comentário é jogado fora, como na máquina.
fn ler_programa(texto: &str) -> Vec<Passo> {
    let mut passos = vec![];
    // Modos: absoluto (G90), milímetros (G21), plano XY (G17).
    let (mut absoluto, mut milimetros, mut plano_xy) = (false, false, false);
    let (mut ferramenta, mut comprimento, mut fuso) = (None, None, false);
    let mut avanco = 0u32;
    let mut pos: [Option<i64>; 3] = [None; 3];
    let mut acabou = false;
    for (n, linha) in texto.lines().enumerate() {
        let onde = format!("linha {}: {linha}", n + 1);
        let linha = linha.trim();
        if linha.is_empty() || (linha.starts_with('(') && linha.ends_with(')')) {
            continue;
        }
        assert!(!acabou, "{onde}: depois do fim do programa");
        let (mut g, mut m, mut t, mut h) = (vec![], None, None, None);
        let mut eixos: [Option<i64>; 5] = [None; 5];
        for palavra in linha.split_whitespace() {
            let (letra, valor) = palavra.split_at(1);
            let v: f64 = valor.parse().unwrap_or_else(|_| panic!("{onde}"));
            let um = (v * 1000.0).round() as i64;
            match letra {
                "G" => g.push(v as u32),
                "M" => m = Some(v as u32),
                "T" => t = Some(v as u32),
                "H" => h = Some(v as u32),
                "S" => assert!(v > 0.0, "{onde}"),
                "F" => avanco = v as u32,
                "X" => eixos[0] = Some(um),
                "Y" => eixos[1] = Some(um),
                "Z" => eixos[2] = Some(um),
                "I" => eixos[3] = Some(um),
                "J" => eixos[4] = Some(um),
                _ => panic!("palavra que o leitor não conhece, {onde}"),
            }
        }
        match m {
            None => {}
            Some(3) => fuso = true,
            Some(5) => fuso = false,
            Some(6) => {
                assert!(!fuso, "troca com o fuso ligado, {onde}");
                ferramenta = Some(t.unwrap_or_else(|| panic!("M6 sem T, {onde}")));
                // A troca pode levar o cabeçote a qualquer lugar.
                (comprimento, pos) = (None, [None; 3]);
            }
            Some(30) => acabou = true,
            Some(_) => panic!("M que o leitor não conhece, {onde}"),
        }
        let mut modo = None;
        for g in g {
            match g {
                0..=3 => modo = Some(g),
                17 => plano_xy = true,
                21 => milimetros = true,
                90 => absoluto = true,
                40 | 80 | 94 => {}
                49 => comprimento = None,
                43 => comprimento = h,
                _ => panic!("G que o leitor não conhece, {onde}"),
            }
        }
        let Some(modo) = modo else {
            assert!(
                eixos.iter().all(Option::is_none),
                "eixo sem G0 a G3, {onde}"
            );
            continue;
        };
        assert!(absoluto && milimetros && plano_xy, "sem os modos, {onde}");
        assert!(eixos.iter().any(Option::is_some), "G sem eixo, {onde}");
        let de = pos;
        for (p, e) in pos.iter_mut().zip(eixos) {
            *p = e.or(*p);
        }
        let ([Some(x0), Some(y0), Some(z0)], [Some(x), Some(y), Some(z)]) = (de, pos) else {
            // Depois da troca, a ferramenta ainda não tem lugar conhecido: só pode andar em rápido.
            assert_eq!(modo, 0, "corte sem posição conhecida, {onde}");
            continue;
        };
        let t = ferramenta.unwrap_or_else(|| panic!("sem ferramenta, {onde}"));
        assert_eq!(comprimento, Some(t), "sem o H da ferramenta, {onde}");
        let movimento = if modo == 0 {
            Movimento::Rapido { x, y, z }
        } else {
            assert!(fuso && avanco > 0, "corta sem fuso ou sem avanço, {onde}");
            if modo == 1 {
                Movimento::Corte { x, y, z, avanco }
            } else {
                let (i, j) = (eixos[3].unwrap_or(0), eixos[4].unwrap_or(0));
                let (cx, cy) = (x0 + i, y0 + j);
                let raios =
                    [(x0, y0), (x, y)].map(|(a, b)| ((a - cx) as f64).hypot((b - cy) as f64));
                assert!(
                    (raios[0] - raios[1]).abs() < 5.0,
                    "raios diferentes, {onde}"
                );
                Movimento::Arco {
                    x,
                    y,
                    z,
                    cx,
                    cy,
                    horario: modo == 2,
                    avanco,
                }
            }
        };
        passos.push(Passo {
            de: (x0, y0, z0),
            movimento,
            diametro: micras(diametro_da_ferramenta(t)),
        });
    }
    assert!(acabou, "programa sem M30");
    passos
}

fn micras(mm: f64) -> i64 {
    (mm * 1000.0).round() as i64
}

// ---------------------------------------------------------------------------------------------
// As peças no texto
// ---------------------------------------------------------------------------------------------

/// Um retângulo que o texto solta da chapa: o canto e os lados da peça que fica, em micrômetros.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Solta {
    programa: usize,
    x: i64,
    y: i64,
    lx: i64,
    ly: i64,
    /// O z mais fundo do contorno.
    fundo: i64,
}

/// Os contornos do programa: cada volta fechada da ferramenta por fora de um retângulo. Uma volta são
/// os cortes entre dois rápidos. Furo de broca não anda em X nem Y, furo de fresa não é retângulo e
/// rasgo não atravessa a chapa (`fundo_da_chapa` é o z mais fundo do programa).
fn pecas_soltas(programa: usize, passos: &[Passo], erros: &mut Vec<String>) -> Vec<Solta> {
    let fundo = passos.iter().map(|p| p.ate().2).min().unwrap_or(0);
    let mut soltas = vec![];
    for volta in passos.split(|p| p.rapido()) {
        let ultima: Vec<&Passo> = volta
            .iter()
            .filter(|p| p.de.2 == fundo && p.ate().2 == fundo)
            .collect();
        if ultima.is_empty() {
            continue;
        }
        let d = ultima[0].diametro;
        let xs = || ultima.iter().flat_map(|p| [p.de.0, p.ate().0]);
        let ys = || ultima.iter().flat_map(|p| [p.de.1, p.ate().1]);
        let (x0, x1) = (xs().min().unwrap_or(0), xs().max().unwrap_or(0));
        let (y0, y1) = (ys().min().unwrap_or(0), ys().max().unwrap_or(0));
        let s = Solta {
            programa,
            x: x0 + d / 2,
            y: y0 + d / 2,
            lx: x1 - x0 - d,
            ly: y1 - y0 - d,
            fundo,
        };
        if let Err(e) = volta_por_fora(&s, &ultima) {
            erros.push(format!("contorno {s:?}: {e}"));
        }
        soltas.push(s);
    }
    soltas
}

/// A volta no fundo dá a volta inteira no retângulo, com o centro sempre a um raio dele: retas
/// paralelas aos lados e arcos de um raio nos cantos. O comprimento andado prova que nada foi pulado.
fn volta_por_fora(s: &Solta, volta: &[&Passo]) -> Result<(), String> {
    let raio = volta[0].diametro as f64 / 2.0;
    let distancia = |x: i64, y: i64| {
        let fora = |v: i64, de: i64, l: i64| (de - v).max(v - de - l).max(0) as f64;
        fora(x, s.x, s.lx).hypot(fora(y, s.y, s.ly))
    };
    let mut andado = 0.0;
    for p in volta {
        let ((x0, y0, _), (x, y, _)) = (p.de, p.ate());
        let mut pontos = vec![(x, y), ((x0 + x) / 2, (y0 + y) / 2)];
        if let Movimento::Arco { cx, cy, .. } = p.movimento {
            let r = ((x - cx) as f64).hypot((y - cy) as f64);
            let corda = ((x - x0) as f64).hypot((y - y0) as f64);
            andado += 2.0 * r * (corda / (2.0 * r)).min(1.0).asin();
            pontos.pop();
            // O meio do arco de canto: a um raio do centro, para longe da peça.
            let (mx, my) = (
                (x0 + x) as f64 / 2.0 - cx as f64,
                (y0 + y) as f64 / 2.0 - cy as f64,
            );
            let k = r / mx.hypot(my).max(1.0);
            pontos.push((cx + (mx * k).round() as i64, cy + (my * k).round() as i64));
        } else {
            andado += ((x - x0) as f64).hypot((y - y0) as f64);
        }
        for (x, y) in pontos {
            if (distancia(x, y) - raio).abs() > 3.0 {
                return Err(format!("({x}, {y}) não está a um raio da peça"));
            }
        }
    }
    let inteira = 2.0 * (s.lx + s.ly) as f64 + 2.0 * PI * raio;
    if andado < inteira - 5.0 {
        return Err(format!("andou {andado:.0} de {inteira:.0} µm"));
    }
    Ok(())
}

/// Como a peça está na chapa: `x`, `y` da peça de corte para a chapa, só com giro.
#[derive(Clone, Copy, Debug)]
struct Quadro {
    solta: Solta,
    quartos: u8,
}

impl Quadro {
    fn na_chapa(&self, x: f64, y: f64) -> (i64, i64) {
        let (x, y) = (micras(x), micras(y));
        let s = &self.solta;
        match self.quartos {
            0 => (s.x + x, s.y + y),
            1 => (s.x + s.lx - y, s.y + x),
            2 => (s.x + s.lx - x, s.y + s.ly - y),
            _ => (s.x + y, s.y + s.ly - x),
        }
    }

    /// O inverso de [`Self::na_chapa`], em milímetros da peça.
    fn na_peca(&self, x: i64, y: i64) -> (f64, f64) {
        let s = &self.solta;
        let (dx, dy) = (x - s.x, y - s.y);
        let (a, b) = match self.quartos {
            0 => (dx, dy),
            1 => (dy, s.lx - dx),
            2 => (s.lx - dx, s.ly - dy),
            _ => (s.ly - dy, dx),
        };
        (a as f64 / 1000.0, b as f64 / 1000.0)
    }
}

/// Folga das medidas da peça no texto (µm): o texto tem 3 casas.
const FOLGA_DA_MEDIDA: i64 = 2;

/// Os dois giros em que a peça solta tem o comprimento e a largura pedidos.
fn quadros(s: &Solta, comprimento: f64, largura: f64) -> Vec<Quadro> {
    let bate = |a: i64, b: f64| (a - micras(b)).abs() <= FOLGA_DA_MEDIDA;
    let mut v = vec![];
    if bate(s.lx, comprimento) && bate(s.ly, largura) {
        v.extend([0, 2]);
    }
    if bate(s.ly, comprimento) && bate(s.lx, largura) {
        v.extend([1, 3]);
    }
    v.into_iter()
        .map(|quartos| Quadro { solta: *s, quartos })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// O corte simulado contra o gabarito
// ---------------------------------------------------------------------------------------------

/// Célula fina do simulador (µm), e a folga de borda (mm) dela: o centro da célula a mais de uma célula
/// da borda tem de estar do lado certo.
const FINA: i64 = 50;
/// Célula para furo de fresa e para o rasgo de ponta a ponta.
const MEDIA: i64 = 100;
const GROSSA: i64 = 250;
/// Folga do fundo (µm): o texto tem 3 casas.
const FOLGA_DO_FUNDO: i64 = 2;

/// Corta a janela de `a` a `b` (cantos opostos, em qualquer ordem, na chapa) com os passos que passam
/// por ela, na ordem do programa.
fn cortar(passos: &[Passo], a: (i64, i64), b: (i64, i64), celula: i64) -> Grade {
    let (x0, y0) = (a.0.min(b.0), a.1.min(b.1));
    let (x1, y1) = (a.0.max(b.0), a.1.max(b.1));
    let mut grade = Grade::janela(x0, y0, x1 - x0, y1 - y0, celula);
    for p in passos {
        let [px0, py0, px1, py1] = p.caixa();
        let r = p.diametro / 2 + celula;
        if px1 + r < x0 || px0 - r > x1 || py1 + r < y0 || py0 - r > y1 {
            continue;
        }
        let (x, y, z) = p.de;
        // O começo do passo entra só para dar a posição.
        let inicio = Movimento::Corte { x, y, z, avanco: 1 };
        grade.executar(&[inicio, p.movimento], p.diametro);
    }
    grade
}

/// Conta as células erradas e guarda a primeira, para a mensagem.
#[derive(Default)]
struct Contagem {
    erradas: usize,
    primeira: Option<String>,
}

impl Contagem {
    fn errou(&mut self, texto: impl FnOnce() -> String) {
        self.erradas += 1;
        if self.primeira.is_none() {
            self.primeira = Some(texto());
        }
    }

    fn fechar(self, o_que: &str, grade: &Grade, erros: &mut Vec<String>) {
        if let Some(p) = self.primeira {
            erros.push(format!("{o_que}: {} células erradas, {p}", self.erradas));
        }
        if let Some(r) = grade.rapidos_em_material().first() {
            erros.push(format!("{o_que}: rápido dentro do material em {r:?}"));
        }
    }
}

/// O furo tem o diâmetro, o fundo e o lugar do gabarito, e nada em volta (1 mm) foi tocado.
fn conferir_furo(passos: &[Passo], q: &Quadro, f: &Furo, erros: &mut Vec<String>) {
    let (cx, cy) = q.na_chapa(f.x, f.y);
    let celula = if f.diametro > 10.0 { MEDIA } else { FINA };
    let meia = micras(f.diametro / 2.0 + 1.0);
    let grade = cortar(
        passos,
        (cx - meia, cy - meia),
        (cx + meia, cy + meia),
        celula,
    );
    let (raio, fundo) = (f.diametro * 500.0, -micras(f.profundidade));
    let mut c = Contagem::default();
    for (x, y, z) in grade.celulas() {
        let d = ((x - cx) as f64).hypot((y - cy) as f64);
        let dentro = d < raio - celula as f64;
        let fora = d > raio + celula as f64;
        if (dentro && (z - fundo).abs() > FOLGA_DO_FUNDO) || (fora && z != 0) {
            c.errou(|| {
                let lado = if dentro { "dentro" } else { "fora" };
                format!("a {d:.0} µm do centro ({lado}) o z é {z} µm")
            });
        }
    }
    let o_que = format!(
        "furo Ø{} × {} em x {}, y {} da peça",
        f.diametro, f.profundidade, f.x, f.y
    );
    c.fechar(&o_que, &grade, erros);
}

/// O rasgo vai de ponta a ponta, com a largura, o fundo e o eixo do gabarito, e nada em volta (1 mm)
/// foi tocado. A peça inteira com célula grossa, e as pontas e o meio com célula fina.
fn conferir_rasgo(
    passos: &[Passo],
    q: &Quadro,
    comprimento: f64,
    eixo: f64,
    erros: &mut Vec<String>,
) {
    let trechos = [
        (0.0, comprimento, GROSSA),
        (0.0, 10.0, FINA),
        (comprimento / 2.0 - 5.0, comprimento / 2.0 + 5.0, FINA),
        (comprimento - 10.0, comprimento, FINA),
    ];
    let meia = LARGURA_DO_RASGO / 2.0;
    let fundo = -micras(PROFUNDIDADE_DO_RASGO);
    for (de, ate, celula) in trechos {
        let folga = celula as f64 / 1000.0;
        let grade = cortar(
            passos,
            q.na_chapa(de, eixo - meia - 1.0),
            q.na_chapa(ate, eixo + meia + 1.0),
            celula,
        );
        let mut c = Contagem::default();
        for (cx, cy, z) in grade.celulas() {
            let (x, y) = q.na_peca(cx, cy);
            // A ponta da peça é do contorno, que passa por ali.
            if x < folga || x > comprimento - folga {
                continue;
            }
            let d = (y - eixo).abs();
            if (d < meia - folga && (z - fundo).abs() > FOLGA_DO_FUNDO)
                || (d > meia + folga && z != 0)
            {
                c.errou(|| format!("em x {x:.3}, a {d:.3} mm do eixo, o z é {z} µm"));
            }
        }
        let o_que = format!(
            "rasgo {LARGURA_DO_RASGO} × {PROFUNDIDADE_DO_RASGO} no eixo y {eixo}, de x {de} a {ate}"
        );
        c.fechar(&o_que, &grade, erros);
    }
}

/// Nos quatro cantos e no meio de cada lado: por fora, o material sai até o fundo; por dentro, os
/// primeiros 2 mm ficam intactos.
fn conferir_borda(passos: &[Passo], q: &Quadro, e: &Esperada, erros: &mut Vec<String>) {
    let (c, l) = (e.comprimento, e.largura);
    let fundo = -micras(e.espessura + PASSAR_DA_CHAPA);
    for (px, py) in [
        (0.0, 0.0),
        (c / 2.0, 0.0),
        (c, 0.0),
        (c, l / 2.0),
        (c, l),
        (c / 2.0, l),
        (0.0, l),
        (0.0, l / 2.0),
    ] {
        let (cx, cy) = q.na_chapa(px, py);
        let grade = cortar(
            passos,
            (cx - 6_000, cy - 6_000),
            (cx + 6_000, cy + 6_000),
            MEDIA,
        );
        let mut cont = Contagem::default();
        for (x, y, z) in grade.celulas() {
            let (u, v) = q.na_peca(x, y);
            let (fu, fv) = ((-u).max(u - c), (-v).max(v - l));
            // Positiva fora da peça, negativa dentro.
            let d = if fu > 0.0 && fv > 0.0 {
                fu.hypot(fv)
            } else {
                fu.max(fv)
            };
            if (d > 0.1 && d < 5.9 && (z - fundo).abs() > FOLGA_DO_FUNDO)
                || (d < -0.1 && d > -2.0 && z != 0)
            {
                cont.errou(|| format!("a {d:.3} mm da borda o z é {z} µm"));
            }
        }
        cont.fechar(&format!("borda perto de x {px}, y {py}"), &grade, erros);
    }
}

/// A peça lisa: nenhum corte por dentro dela, em nenhum passo do programa.
fn conferir_lisa(passos: &[Passo], q: &Quadro, erros: &mut Vec<String>) {
    let s = &q.solta;
    for p in passos.iter().filter(|p| p.ate().2 < 0 || p.de.2 < 0) {
        let [x0, y0, x1, y1] = p.caixa();
        let r = p.diametro / 2 - FOLGA_DA_MEDIDA;
        // O círculo inteiro do arco de canto entra na peça; a volta de fora já foi conferida.
        let arco_de_canto = matches!(p.movimento, Movimento::Arco { .. }) && x1 - x0 == p.diametro;
        if !arco_de_canto
            && x1 + r > s.x
            && x0 - r < s.x + s.lx
            && y1 + r > s.y
            && y0 - r < s.y + s.ly
        {
            erros.push(format!("peça lisa cortada por {p:?}"));
            return;
        }
    }
}

/// O que a conferência achou, e onde está cada furo do gabarito na chapa (programa, x e y em µm).
#[derive(Default)]
struct Resultado {
    erros: Vec<String>,
    furos: Vec<(&'static str, usize, i64, i64)>,
    rasgos: usize,
    contornos: usize,
    sem_gabarito: usize,
}

/// Os erros da peça `e` no lugar `s`, no melhor dos giros.
fn conferir_peca(passos: &[Passo], s: &Solta, e: &Esperada) -> (Vec<String>, Quadro) {
    quadros(s, e.comprimento, e.largura)
        .into_iter()
        .map(|q| {
            let mut erros = vec![];
            for f in &e.furos {
                conferir_furo(passos, &q, f, &mut erros);
            }
            if let Some(eixo) = e.rasgo {
                conferir_rasgo(passos, &q, e.comprimento, eixo, &mut erros);
            }
            if e.lisa {
                conferir_lisa(passos, &q, &mut erros);
            }
            (erros, q)
        })
        .min_by_key(|(erros, _)| erros.len())
        .expect("a peça tem a medida")
}

/// Lê os textos dos programas de um tamanho e compara com o gabarito.
fn conferir(g: &Gabarito, textos: &[String]) -> Resultado {
    let mut r = Resultado::default();
    let programas: Vec<Vec<Passo>> = textos.iter().map(|t| ler_programa(t)).collect();
    let mut soltas: Vec<Solta> = vec![];
    for (i, passos) in programas.iter().enumerate() {
        soltas.extend(pecas_soltas(i, passos, &mut r.erros));
    }
    for e in esperadas(g) {
        let fundo = -micras(e.espessura + PASSAR_DA_CHAPA);
        // Das peças soltas com esta medida e esta espessura, a que menos erra. Cada uma serve uma vez:
        // a lateral esquerda e a direita têm a mesma medida e só uma pode ser cada uma.
        let melhor = soltas
            .iter()
            .enumerate()
            .filter(|(_, s)| s.fundo == fundo && !quadros(s, e.comprimento, e.largura).is_empty())
            .map(|(i, s)| (i, conferir_peca(&programas[s.programa], s, &e)))
            .min_by_key(|(_, (erros, _))| erros.len());
        let Some((i, (erros, q))) = melhor else {
            r.erros.push(format!(
                "{}: nenhum contorno solta {} x {} x {} mm",
                e.nome, e.comprimento, e.largura, e.espessura
            ));
            continue;
        };
        let s = soltas.remove(i);
        let passos = &programas[s.programa];
        let mut erros = erros;
        conferir_borda(passos, &q, &e, &mut erros);
        r.erros
            .extend(erros.into_iter().map(|m| format!("{}: {m}", e.nome)));
        r.contornos += 1;
        r.rasgos += usize::from(e.rasgo.is_some());
        for f in &e.furos {
            let (x, y) = q.na_chapa(f.x, f.y);
            r.furos.push((e.nome, s.programa, x, y));
        }
    }
    conferir_porta(&programas, &soltas, &mut r);
    r.sem_gabarito = soltas.len();
    r
}

/// O gabarito dá o caneco de baixo da porta, mas não a medida dela. A porta é a peça de 18 mm em que ele
/// aparece no lugar certo a partir de um canto, em qualquer dos quatro giros.
fn conferir_porta(programas: &[Vec<Passo>], soltas: &[Solta], r: &mut Resultado) {
    let fundo = -micras(18.0 + PASSAR_DA_CHAPA);
    // Na peça de corte, 1 mm a menos em cada borda: 100 − 1 = 99 e 22,5 − 1 = 21,5.
    let caneco = Furo {
        x: CANECO_X - FITA,
        y: CANECO_Y - FITA,
        diametro: CANECO.0,
        profundidade: CANECO.1,
    };
    let mut menos: Option<Vec<String>> = None;
    for s in soltas.iter().filter(|s| s.fundo == fundo) {
        for quartos in 0..4 {
            let q = Quadro { solta: *s, quartos };
            let mut erros = vec![];
            conferir_furo(&programas[s.programa], &q, &caneco, &mut erros);
            if erros.is_empty() {
                let (x, y) = q.na_chapa(caneco.x, caneco.y);
                r.furos.push(("Porta", s.programa, x, y));
                return;
            }
            menos.get_or_insert(erros);
        }
    }
    r.erros.push(format!(
        "Porta: nenhuma peça de 18 mm tem o caneco: {menos:?}"
    ));
}

/// Confere um tamanho e exige que tudo tenha sido conferido: 7 contornos, 3 rasgos, os pinos das duas
/// laterais e o caneco da porta.
fn provar(g: &Gabarito, frente_com_veio: bool) {
    let r = conferir(g, &textos(g, frente_com_veio));
    assert!(r.erros.is_empty(), "{}:\n{}", g.nome, r.erros.join("\n"));
    assert_eq!((r.contornos, r.rasgos), (7, 3), "{}", g.nome);
    assert_eq!(r.furos.len(), 2 * g.pinos.len() + 1, "{}", g.nome);
    println!(
        "{}: {} contornos, {} rasgos, {} furos conferidos; {} peças soltas sem medida no gabarito",
        g.nome,
        r.contornos,
        r.rasgos,
        r.furos.len(),
        r.sem_gabarito
    );
}

#[test]
fn balcao_de_400_corta_o_gabarito() {
    provar(&PEQUENO, true);
}

#[test]
fn balcao_de_800_corta_o_gabarito() {
    provar(&MEDIO, true);
}

/// Com a frente em material com veio, a porta e a frente de gaveta de 2697 mm (2695 de corte) teriam de
/// atravessar os 1830 mm úteis da chapa: o programa recusa e não grava G-code nenhum.
#[test]
fn balcao_de_2700_com_veio_na_frente_nao_sai() {
    let saida = gcode_do_projeto(&projeto(&LARGO, true), &perfil_de_teste());
    assert!(saida.arquivos.is_empty());
    let grandes = saida
        .verificacoes
        .iter()
        .filter(|v| v.nivel == Nivel::Erro && v.codigo == "FB002")
        .count();
    assert_eq!(grandes, 2, "{:?}", saida.verificacoes);
}

/// Sem veio na frente, a porta e a frente giram e cabem. O gabarito não depende do veio.
#[test]
fn balcao_de_2700_sem_veio_na_frente_corta_o_gabarito() {
    provar(&LARGO, false);
}

// ---------------------------------------------------------------------------------------------
// A prova pega erro
// ---------------------------------------------------------------------------------------------

/// Um pino da lateral 0,2 mm fora, só no texto: a conferência acusa o furo daquela lateral.
#[test]
fn furo_fora_do_lugar_no_texto_e_acusado() {
    let mut t = textos(&PEQUENO, true);
    let (nome, programa, x, y) = conferir(&PEQUENO, &t).furos[0];
    let ponto = |x: i64| format!("X{:.3} Y{:.3}", x as f64 / 1000.0, y as f64 / 1000.0);
    let torto = t[programa].replace(&ponto(x), &ponto(x + 200));
    assert_ne!(torto, t[programa], "o furo está no texto");
    t[programa] = torto;
    let erros = conferir(&PEQUENO, &t).erros;
    assert!(
        erros
            .iter()
            .any(|e| e.starts_with(nome) && e.contains("furo Ø5 × 11")),
        "{erros:?}"
    );
}

/// O rasgo com 7,9 mm em vez de 8, só no texto: a conferência acusa os três rasgos.
#[test]
fn rasgo_raso_no_texto_e_acusado() {
    let mut t = textos(&PEQUENO, true);
    for texto in &mut t {
        *texto = texto.replace("Z-8.000", "Z-7.900");
    }
    let erros = conferir(&PEQUENO, &t).erros;
    for nome in ["Lateral esquerda", "Lateral direita", "Base"] {
        assert!(
            erros
                .iter()
                .any(|e| e.starts_with(nome) && e.contains("rasgo")),
            "{nome}: {erros:?}"
        );
    }
}
