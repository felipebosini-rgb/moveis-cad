//! O balcão do gabarito até o G-code: o TEXTO de cada programa, lido como a máquina leria, corta o que
//! o gabarito calculado à mão diz.
//!
//! Os números esperados vêm de `gabarito/a.json` e `gabarito/b.json` (piloto simulado) e das regras de
//! furação da especificação (`2026-12-04-nucleo-de-chapas.md`), com a conta em cada comentário. São os
//! mesmos de `gabarito_balcao.rs`. Nada esperado é lido do programa: nem a lista de peças, nem o plano
//! de corte, nem a trajetória, nem os comentários do G-code.
//!
//! Duas medidas têm origem mais fraca que as outras:
//! - **Prateleira.** `a.json` diz 306 e 506 de largura (sem a folga do rasgo). Os 305,8 e 505,8 daqui são
//!   o ajuste feito depois de comparar com o programa: 305,75 e 505,75, arredondados ao décimo.
//! - **Porta.** `a.json` a deixa fora do gabarito e só dá 444,5 × (largura − 3) como hipótese:
//!   sobreposição total, travessa deitada e folga de 3 no meio da divisória. É essa hipótese que se confere.
//!
//! Como a prova anda:
//! 1. [`ler_programa`] lê o texto, com um leitor próprio, e devolve os movimentos de cada ferramenta.
//! 2. As peças são achadas pela forma do contorno que atravessa a chapa.
//! 3. As peças de cada programa cabem na área útil, com uma fresa entre elas, e nenhum corte até o fundo
//!    entra numa peça, fora o furo passante de broca.
//! 4. A posição dos furos e a largura do rasgo saem por conta, dos números do texto.
//! 5. O simulador de remoção (`comum::simulador`) corta a chapa nas janelas que interessam, e o que
//!    sobrou é comparado com o gabarito. A peça pode estar girada na chapa, nunca espelhada.
//!
//! **O que a porta não prova: a mão.** Os dois canecos ficam a 100 de cada ponta, então a porta à direita,
//! que é o espelho, tem os mesmos canecos da porta à esquerda girada de meia volta. Só o puxador
//! distingue uma da outra, e o gabarito não calculou o furo dele. Prova-se que o caneco de baixo está na
//! borda certa (na altura da porta, não na largura), não de que lado a porta abre. O veio também não é
//! provado: uma porta deitada na chapa passaria.
//!
//! Só a face de cima. Fora daqui, porque o G-code não faz: o verso (o rasgo e os tambores da travessa
//! traseira, os tambores da travessa frontal e da divisória, os furos da lateral da gaveta) e os furos
//! de borda (haste do minifix e cavilha), que são de bancada. Fora daqui, porque o gabarito não
//! calculou: os outros furos da face de cima (pinos das travessas e da divisória, cavilha, corrediça, calço,
//! suporte, puxador, tambor da base e caneco de cima) e a medida das outras peças (fundo, rodapé, divisória, frente e caixa da
//! gaveta). Dessas só se confere que são tantas quantas o balcão tem.
//!
//! **Corte a mais.** Nas travessas, na prateleira e no fundo da gaveta, qualquer corte por dentro é acusado.
//! Na lateral, na base e na porta, longe dos furos e do rasgo conferidos, NÃO é visto um rasgo, sulco ou
//! furo a mais que não atravesse a chapa, nem um furo de broca a mais mesmo que atravesse. Nas peças sem
//! medida no gabarito, também não.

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
/// Altura da porta na peça final, hipótese de `a.json`: 444,5. É o comprimento dela.
const ALTURA_DA_PORTA: f64 = 444.5;
/// Folga da porta na largura: 1,5 de cada lado do móvel.
const FOLGA_DA_PORTA: f64 = 3.0;
/// Peças que saem na chapa sem medida no gabarito: fundo, rodapé, divisória, porta (só hipótese), frente
/// de gaveta, duas laterais de gaveta, contrafrente e traseira.
const SEM_GABARITO: usize = 9;

/// Área útil da chapa de 2750 × 1850 com refilo de 10 (µm): x de 10 a 2740, y de 10 a 1840.
const UTIL_X: (i64, i64) = (10_000, 2_740_000);
const UTIL_Y: (i64, i64) = (10_000, 1_840_000);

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
    /// Comprimento e largura. `a.json` diz profundidade − 44 (306 e 506). Aqui vale o ajuste posterior à
    /// comparação com o programa: profundidade − 44,25, arredondada ao décimo pelo motor.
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
    prateleira: (368.0, 305.8), // 305,75; a.json: 306
    fundo_da_gaveta: (344.6, 300.0),
    eixo_do_rasgo: 328.8, // 328,75
    pinos: &[50.0, 300.0],
};
const MEDIO: Gabarito = Gabarito {
    nome: "médio",
    largura: 800.0,
    profundidade: 550.0,
    base: 770.0,
    prateleira: (768.0, 505.8), // 505,75; a.json: 506
    fundo_da_gaveta: (744.6, 500.0),
    eixo_do_rasgo: 528.8, // 528,75
    pinos: &[50.0, 275.0, 500.0],
};
const LARGO: Gabarito = Gabarito {
    nome: "largo",
    largura: 2700.0,
    profundidade: 550.0,
    base: 2670.0,
    prateleira: (2668.0, 505.8), // 505,75; a.json: 506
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
        // Os tambores e o rasgo das travessas são no verso: a face de cima fica intacta.
        Esperada {
            lisa: true,
            ..peca("Travessa frontal", g.base, 80.0 - FITA, 15.0)
        },
        Esperada {
            lisa: true,
            ..peca("Travessa traseira", g.base, 80.0 - FITA, 15.0)
        },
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

/// T2 e T3 são brocas; as outras são fresas.
fn e_broca(t: u32) -> bool {
    matches!(t, 2 | 3)
}

/// Um movimento lido, com o ponto de onde a ferramenta vem e o diâmetro dela, em micrômetros.
#[derive(Clone, Copy, Debug)]
struct Passo {
    de: (i64, i64, i64),
    movimento: Movimento,
    diametro: i64,
    broca: bool,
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

    /// O z mais fundo do passo.
    fn mais_fundo(&self) -> i64 {
        self.de.2.min(self.ate().2)
    }

    /// Quanto o arco gira, em radianos, no sentido que o texto manda (horário é negativo). Começo igual ao
    /// fim é a volta inteira. Zero para reta.
    fn varredura(&self) -> f64 {
        let Movimento::Arco {
            x,
            y,
            cx,
            cy,
            horario,
            ..
        } = self.movimento
        else {
            return 0.0;
        };
        let angulo = |x: i64, y: i64| ((y - cy) as f64).atan2((x - cx) as f64);
        let giro = angulo(x, y) - angulo(self.de.0, self.de.1);
        match horario {
            true if giro >= 0.0 => giro - 2.0 * PI,
            false if giro <= 0.0 => giro + 2.0 * PI,
            _ => giro,
        }
    }

    /// O centro da ferramenta (µm) na fração `t` do passo, de 0 a 1.
    fn em(&self, t: f64) -> (f64, f64) {
        let ((x0, y0, _), (x, y, _)) = (self.de, self.ate());
        if let Movimento::Arco { cx, cy, .. } = self.movimento {
            let (dx, dy) = ((x0 - cx) as f64, (y0 - cy) as f64);
            let (sen, cos) = (self.varredura() * t).sin_cos();
            return (
                cx as f64 + dx * cos - dy * sen,
                cy as f64 + dx * sen + dy * cos,
            );
        }
        (
            x0 as f64 + (x - x0) as f64 * t,
            y0 as f64 + (y - y0) as f64 * t,
        )
    }

    /// A menor distância (µm) do centro da ferramenta ao retângulo da peça; zero é dentro dela.
    fn distancia(&self, s: &Solta) -> f64 {
        let em = |t: f64| {
            let (x, y) = self.em(t);
            s.distancia(x, y)
        };
        if matches!(self.movimento, Movimento::Arco { .. }) {
            // Um ponto por grau, no máximo: num raio de 20 mm, erra menos de 1 µm.
            let n = self.varredura().abs().to_degrees().ceil().max(1.0);
            return (0..=n as u32)
                .map(|k| em(f64::from(k) / n))
                .fold(f64::INFINITY, f64::min);
        }
        // Na reta, a distância a um retângulo é convexa: a busca ternária acha o mínimo.
        let (mut a, mut b) = (0.0, 1.0);
        for _ in 0..60 {
            let (m1, m2) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
            if em(m1) <= em(m2) {
                b = m2;
            } else {
                a = m1;
            }
        }
        em((a + b) / 2.0).min(em(0.0)).min(em(1.0))
    }

    /// O disco da ferramenta entra no retângulo da peça.
    fn entra_em(&self, s: &Solta) -> bool {
        self.distancia(s) < (self.diametro / 2 - FOLGA_DA_MEDIDA) as f64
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
            // Abaixo do topo da chapa sem se saber onde: pode estar dentro do material.
            assert!(
                [de[2], pos[2]].into_iter().flatten().all(|z| z >= 0),
                "rápido abaixo do topo sem posição conhecida, {onde}"
            );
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
            broca: e_broca(t),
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
    /// Diâmetro da fresa do contorno.
    fresa: i64,
}

impl Solta {
    /// Distância (µm) do ponto ao retângulo; zero dentro dele.
    fn distancia(&self, x: f64, y: f64) -> f64 {
        let fora = |v: f64, de: i64, l: i64| (de as f64 - v).max(v - (de + l) as f64).max(0.0);
        fora(x, self.x, self.lx).hypot(fora(y, self.y, self.ly))
    }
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
            fresa: d,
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
    let mut andado = 0.0;
    for p in volta {
        let ((x0, y0, _), (x, y, _)) = (p.de, p.ate());
        if let Movimento::Arco { cx, cy, .. } = p.movimento {
            let giro = p.varredura().abs();
            // Pouco mais de meio grau de folga para as 3 casas do texto.
            if giro > PI / 2.0 + 0.01 {
                return Err(format!(
                    "arco de canto de {:.0}° até ({x}, {y})",
                    giro.to_degrees()
                ));
            }
            andado += giro * ((x - cx) as f64).hypot((y - cy) as f64);
        } else {
            andado += ((x - x0) as f64).hypot((y - y0) as f64);
        }
        for t in [0.5, 1.0] {
            let (x, y) = p.em(t);
            if (s.distancia(x, y) - raio).abs() > 3.0 {
                return Err(format!("({x:.0}, {y:.0}) não está a um raio da peça"));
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
    let o_que = format!(
        "furo Ø{} × {} em x {}, y {} da peça",
        f.diametro, f.profundidade, f.x, f.y
    );
    let celula = if f.diametro > 10.0 { MEDIA } else { FINA };
    let meia = micras(f.diametro / 2.0 + 1.0);
    let grade = cortar(
        passos,
        (cx - meia, cy - meia),
        (cx + meia, cy + meia),
        celula,
    );
    conferir_centro(passos, (cx, cy), f, &o_que, erros);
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
    c.fechar(&o_que, &grade, erros);
}

/// O centro e o diâmetro do furo, pelos números do texto: a caixa de tudo o que corta dentro do círculo
/// dele, com 2 µm de folga. A grade só vê erro maior que uma célula.
fn conferir_centro(
    passos: &[Passo],
    (cx, cy): (i64, i64),
    f: &Furo,
    o_que: &str,
    erros: &mut Vec<String>,
) {
    let raio = micras(f.diametro / 2.0);
    let mut caixa: Option<[i64; 4]> = None;
    for p in passos.iter().filter(|p| p.mais_fundo() < 0) {
        let r = p.diametro / 2;
        let [x0, y0, x1, y1] = p.caixa();
        let fora = |c: i64, a: i64, b: i64| (a - c).max(c - b).max(0) as f64;
        if fora(cx, x0, x1).hypot(fora(cy, y0, y1)) >= (raio + r - FOLGA_DA_MEDIDA) as f64 {
            continue;
        }
        let nova = [x0 - r, y0 - r, x1 + r, y1 + r];
        let c = caixa.get_or_insert(nova);
        *c = [
            c[0].min(nova[0]),
            c[1].min(nova[1]),
            c[2].max(nova[2]),
            c[3].max(nova[3]),
        ];
    }
    let Some([x0, y0, x1, y1]) = caixa else {
        erros.push(format!("{o_que}: nada corta ali"));
        return;
    };
    // Vezes 2, para não perder meio micrômetro na divisão.
    let (dx, dy) = (x0 + x1 - 2 * cx, y0 + y1 - 2 * cy);
    if dx.abs().max(dy.abs()) > 2 * FOLGA_DA_MEDIDA {
        erros.push(format!(
            "{o_que}: o centro está a ({}, {}) µm do lugar",
            dx as f64 / 2.0,
            dy as f64 / 2.0
        ));
    }
    if (x1 - x0 - 2 * raio).abs().max((y1 - y0 - 2 * raio).abs()) > 2 * FOLGA_DA_MEDIDA {
        erros.push(format!("{o_que}: abre {} x {} µm", x1 - x0, y1 - y0));
    }
}

/// A largura do rasgo por conta, na peça inteira: nenhum corte que encosta nele passa de meia largura do
/// eixo, e os cortes no fundo chegam às duas bordas de ponta a ponta.
fn conferir_largura_do_rasgo(
    passos: &[Passo],
    q: &Quadro,
    comprimento: f64,
    eixo: f64,
    erros: &mut Vec<String>,
) {
    let o_que = format!("rasgo no eixo y {eixo}, largura");
    let meia = LARGURA_DO_RASGO / 2.0;
    let folga = FOLGA_DA_MEDIDA as f64 / 1000.0;
    let fundo = -micras(PROFUNDIDADE_DO_RASGO);
    // Trechos de x em que um corte no fundo faz a borda da frente e a de trás.
    let mut bordas: [Vec<(f64, f64)>; 2] = [vec![], vec![]];
    for p in passos.iter().filter(|p| p.mais_fundo() < 0) {
        let raio = p.diametro as f64 / 2000.0;
        let [ax, ay, bx, by] = p.caixa();
        let (a, b) = (q.na_peca(ax, ay), q.na_peca(bx, by));
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1) - raio, a.1.max(b.1) + raio);
        // O contorno anda por fora da peça; o que não encosta na faixa não é do rasgo.
        if x1 < -folga
            || x0 > comprimento + folga
            || y1 <= eixo - meia + folga
            || y0 >= eixo + meia - folga
        {
            continue;
        }
        if y0 < eixo - meia - folga || y1 > eixo + meia + folga {
            erros.push(format!(
                "{o_que}: o corte de x {x0:.3} a {x1:.3} abre de {:.3} a {:.3} do eixo",
                y0 - eixo,
                y1 - eixo
            ));
            return;
        }
        // Só a reta paralela ao rasgo, no fundo, faz borda.
        if p.de.2 == fundo && p.ate().2 == fundo && y1 - y0 - 2.0 * raio <= folga {
            if y0 <= eixo - meia + folga {
                bordas[0].push((x0, x1));
            }
            if y1 >= eixo + meia - folga {
                bordas[1].push((x0, x1));
            }
        }
    }
    for (lado, mut trechos) in ["da frente", "de trás"].into_iter().zip(bordas) {
        trechos.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut feito = 0.0;
        for (x0, x1) in trechos {
            if x0 > feito + folga {
                break;
            }
            feito = x1.max(feito);
        }
        if feito < comprimento - folga {
            erros.push(format!(
                "{o_que}: a borda {lado} não é cortada em x {feito:.3}"
            ));
        }
    }
}

/// O rasgo vai de ponta a ponta, com a largura, o fundo e o eixo do gabarito, e nada em volta (1 mm)
/// foi tocado. A largura exata sai por conta; a grade prova que não sobrou material. A peça inteira com
/// célula grossa, e as pontas e o meio com célula fina.
fn conferir_rasgo(
    passos: &[Passo],
    q: &Quadro,
    comprimento: f64,
    eixo: f64,
    erros: &mut Vec<String>,
) {
    conferir_largura_do_rasgo(passos, q, comprimento, eixo, erros);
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
    let corte = passos
        .iter()
        .find(|p| p.mais_fundo() < 0 && p.entra_em(&q.solta));
    if let Some(p) = corte {
        erros.push(format!("peça lisa cortada por {p:?}"));
    }
}

/// As peças de um programa na chapa: todas na área útil, com uma fresa entre duas quaisquer, e nenhum
/// corte até o fundo dentro delas, fora o furo passante de broca.
fn conferir_chapa(passos: &[Passo], soltas: &[Solta], erros: &mut Vec<String>) {
    let folga = FOLGA_DA_MEDIDA;
    for (i, s) in soltas.iter().enumerate() {
        if s.x < UTIL_X.0 - folga
            || s.y < UTIL_Y.0 - folga
            || s.x + s.lx > UTIL_X.1 + folga
            || s.y + s.ly > UTIL_Y.1 + folga
        {
            erros.push(format!("peça fora da área útil: {s:?}"));
        }
        for o in &soltas[i + 1..] {
            let vao = |a: i64, la: i64, b: i64, lb: i64| (b - a - la).max(a - b - lb);
            let entre = vao(s.x, s.lx, o.x, o.lx).max(vao(s.y, s.ly, o.y, o.ly));
            if entre < s.fresa.max(o.fresa) - folga {
                erros.push(format!("só {entre} µm entre as peças {s:?} e {o:?}"));
            }
        }
        // O contorno passa da chapa; até a face de baixo já é corte até o fundo.
        let face_de_baixo = s.fundo + micras(PASSAR_DA_CHAPA);
        let atravessa = passos.iter().find(|p| {
            let reto = (p.de.0, p.de.1) == (p.ate().0, p.ate().1);
            p.mais_fundo() <= face_de_baixo + FOLGA_DO_FUNDO && !(p.broca && reto) && p.entra_em(s)
        });
        if let Some(p) = atravessa {
            erros.push(format!("corte até o fundo dentro da peça {s:?}: {p:?}"));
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
        let do_programa = pecas_soltas(i, passos, &mut r.erros);
        conferir_chapa(passos, &do_programa, &mut r.erros);
        soltas.extend(do_programa);
    }
    let esperadas = esperadas(g);
    for e in &esperadas {
        let fundo = -micras(e.espessura + PASSAR_DA_CHAPA);
        // Das peças soltas com esta medida e esta espessura, a que menos erra. Cada uma serve uma vez:
        // a lateral esquerda e a direita têm a mesma medida e só uma pode ser cada uma.
        let melhor = soltas
            .iter()
            .enumerate()
            .filter(|(_, s)| s.fundo == fundo && !quadros(s, e.comprimento, e.largura).is_empty())
            .map(|(i, s)| (i, conferir_peca(&programas[s.programa], s, e)))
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
        conferir_borda(passos, &q, e, &mut erros);
        r.erros
            .extend(erros.into_iter().map(|m| format!("{}: {m}", e.nome)));
        r.contornos += 1;
        r.rasgos += usize::from(e.rasgo.is_some());
        for f in &e.furos {
            let (x, y) = q.na_chapa(f.x, f.y);
            r.furos.push((e.nome, s.programa, x, y));
        }
    }
    conferir_porta(g, &programas, &soltas, &mut r);
    conferir_sobras(&esperadas, &soltas, &mut r.erros);
    r.sem_gabarito = soltas.len();
    r
}

/// O que sobrou é só o que o gabarito não mede, na quantidade do balcão, e nada com a medida de uma peça
/// que ele mede (seria uma peça a mais).
fn conferir_sobras(esperadas: &[Esperada], soltas: &[Solta], erros: &mut Vec<String>) {
    if soltas.len() != SEM_GABARITO {
        erros.push(format!(
            "sobraram {} peças sem medida no gabarito, e são {SEM_GABARITO}",
            soltas.len()
        ));
    }
    for s in soltas {
        for e in esperadas {
            if s.fundo == -micras(e.espessura + PASSAR_DA_CHAPA)
                && !quadros(s, e.comprimento, e.largura).is_empty()
            {
                erros.push(format!("sobra com a medida de {}: {s:?}", e.nome));
            }
        }
    }
}

/// A porta é a peça de 18 mm com a medida da hipótese de `a.json` e o caneco de baixo no lugar, num dos
/// dois giros em que a medida bate. De que lado ela abre não se prova (ver o topo do arquivo).
fn conferir_porta(g: &Gabarito, programas: &[Vec<Passo>], soltas: &[Solta], r: &mut Resultado) {
    // Na peça de corte, 1 mm a menos em cada borda: 444,5 − 2 = 442,5; 400 − 3 − 2 = 395; 100 − 1 = 99;
    // 22,5 − 1 = 21,5.
    let porta = Esperada {
        nome: "Porta",
        comprimento: ALTURA_DA_PORTA - 2.0 * FITA,
        largura: g.largura - FOLGA_DA_PORTA - 2.0 * FITA,
        espessura: 18.0,
        furos: vec![Furo {
            x: CANECO_X - FITA,
            y: CANECO_Y - FITA,
            diametro: CANECO.0,
            profundidade: CANECO.1,
        }],
        rasgo: None,
        lisa: false,
    };
    let fundo = -micras(porta.espessura + PASSAR_DA_CHAPA);
    let melhor = soltas
        .iter()
        .filter(|s| s.fundo == fundo && !quadros(s, porta.comprimento, porta.largura).is_empty())
        .map(|s| conferir_peca(&programas[s.programa], s, &porta))
        .min_by_key(|(erros, _)| erros.len());
    let Some((mut erros, q)) = melhor else {
        r.erros.push(format!(
            "Porta: nenhum contorno solta {} x {} x {} mm",
            porta.comprimento, porta.largura, porta.espessura
        ));
        return;
    };
    conferir_borda(&programas[q.solta.programa], &q, &porta, &mut erros);
    r.erros
        .extend(erros.into_iter().map(|m| format!("Porta: {m}")));
    let (x, y) = q.na_chapa(porta.furos[0].x, porta.furos[0].y);
    r.furos.push(("Porta", q.solta.programa, x, y));
}

/// Confere um tamanho e exige que tudo tenha sido conferido: 7 contornos, 3 rasgos, os pinos das duas
/// laterais e o caneco da porta. As sobras já são contadas em [`conferir_sobras`].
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

// Daqui para baixo, os testes das correções da revisão (M1 a M5, B1, B2 e B4): cada um muda só o texto, com
// um erro que a primeira versão desta prova deixava passar. A exceção é a das peças perto demais, que ela
// acusava só pela borda da vizinha.

/// Um trecho do texto: do rápido em X e Y até o próximo, ou até um comentário ou a subida de troca. É um
/// furo, um rasgo ou um contorno.
struct Trecho {
    linhas: std::ops::Range<usize>,
    /// (x0, y0, x1, y1) dos pontos escritos nele, em µm.
    caixa: [i64; 4],
}

/// X e Y escritos na linha, em µm.
fn ponto(linha: &str) -> Option<(i64, i64)> {
    let eixo = |letra: char| {
        linha
            .split_whitespace()
            .find_map(|p| p.strip_prefix(letra)?.parse().ok())
            .map(micras)
    };
    Some((eixo('X')?, eixo('Y')?))
}

fn escrito(x: i64, y: i64) -> String {
    format!("X{:.3} Y{:.3}", x as f64 / 1000.0, y as f64 / 1000.0)
}

fn trechos(texto: &str) -> Vec<Trecho> {
    let linhas: Vec<&str> = texto.lines().collect();
    let mut v = vec![];
    let mut i = 0;
    while i < linhas.len() {
        let inicio = i;
        i += 1;
        if !linhas[inicio].starts_with("G0 X") {
            continue;
        }
        while i < linhas.len()
            && !["G0 X", "(", "G0 Z50"]
                .iter()
                .any(|fim| linhas[i].starts_with(fim))
        {
            i += 1;
        }
        let mut caixa = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
        for (x, y) in linhas[inicio..i].iter().filter_map(|l| ponto(l)) {
            caixa = [
                caixa[0].min(x),
                caixa[1].min(y),
                caixa[2].max(x),
                caixa[3].max(y),
            ];
        }
        v.push(Trecho {
            linhas: inicio..i,
            caixa,
        });
    }
    v
}

/// Troca cada trecho escolhido pelas linhas que `muda` devolve. Tem de achar pelo menos um.
fn mudar(
    texto: &str,
    escolhe: impl Fn(&Trecho) -> bool,
    muda: impl Fn(&[&str]) -> Vec<String>,
) -> String {
    let linhas: Vec<&str> = texto.lines().collect();
    let escolhidos: Vec<Trecho> = trechos(texto).into_iter().filter(|t| escolhe(t)).collect();
    assert!(!escolhidos.is_empty(), "nenhum trecho para mudar");
    let mut saida: Vec<String> = vec![];
    let mut i = 0;
    for t in escolhidos {
        saida.extend(linhas[i..t.linhas.start].iter().map(|l| l.to_string()));
        saida.extend(muda(&linhas[t.linhas.clone()]));
        i = t.linhas.end;
    }
    saida.extend(linhas[i..].iter().map(|l| l.to_string()));
    saida.join("\n")
}

/// As linhas com cada ponto trocado por `f`.
fn com_pontos(linhas: &[&str], f: impl Fn(i64, i64) -> (i64, i64)) -> Vec<String> {
    linhas
        .iter()
        .map(|l| match ponto(l) {
            Some((x, y)) => {
                let (nx, ny) = f(x, y);
                l.replace(&escrito(x, y), &escrito(nx, ny))
            }
            None => l.to_string(),
        })
        .collect()
}

/// O trecho é o contorno da peça.
fn contorno_de(s: &Solta) -> impl Fn(&Trecho) -> bool {
    let r = s.fresa / 2;
    let caixa = [s.x - r, s.y - r, s.x + s.lx + r, s.y + s.ly + r];
    move |t| t.caixa == caixa
}

/// Os textos do balcão pequeno e a peça solta de lados `a` e `b` (mm, em qualquer giro) e espessura `e`.
fn textos_e_peca(a: f64, b: f64, e: f64) -> (Vec<String>, Solta) {
    let t = textos(&PEQUENO, true);
    let s = t
        .iter()
        .enumerate()
        .flat_map(|(i, t)| pecas_soltas(i, &ler_programa(t), &mut vec![]))
        .find(|s| s.fundo == -micras(e + PASSAR_DA_CHAPA) && !quadros(s, a, b).is_empty())
        .expect("a peça está no texto");
    (t, s)
}

/// Um mergulho da última fresa do programa em (x, y) até `z`, tudo em µm, depois do último corte.
fn com_mergulho(texto: &str, x: i64, y: i64, z: i64) -> String {
    let onde = texto.rfind("G0 Z50.000").expect("subida final");
    let p = escrito(x, y);
    let z = z as f64 / 1000.0;
    format!(
        "{}G0 {p}\nG1 {p} Z{z:.3} F3000\nG0 Z10.000\n{}",
        &texto[..onde],
        &texto[onde..]
    )
}

fn acusa(textos: &[String], pedacos: &[&str]) {
    let erros = conferir(&PEQUENO, textos).erros;
    assert!(
        erros.iter().any(|e| pedacos.iter().all(|p| e.contains(p))),
        "nenhum erro com {pedacos:?}: {erros:#?}"
    );
}

/// M1: a porta 0,2 mm mais alta não é a porta.
#[test]
fn porta_fora_da_medida_e_acusada() {
    let (mut t, s) = textos_e_peca(442.5, 395.0, 18.0);
    let meio = s.x + s.lx / 2;
    let i = s.programa;
    t[i] = mudar(&t[i], contorno_de(&s), |l| {
        com_pontos(l, |x, y| (if x > meio { x + 200 } else { x }, y))
    });
    acusa(&t, &["Porta: nenhum contorno solta 442.5 x 395 x 18"]);
}

/// M1: o caneco a 21,5 da ponta da porta, e não da borda da altura. Num quarto de volta ele cairia no
/// lugar, mas a medida da porta não.
#[test]
fn caneco_na_borda_errada_da_porta_e_acusado() {
    let (mut t, s) = textos_e_peca(442.5, 395.0, 18.0);
    let (_, i, cx, cy) = *conferir(&PEQUENO, &t).furos.last().expect("caneco");
    assert_eq!(i, s.programa);
    let q = Quadro {
        solta: s,
        quartos: 3,
    };
    let (nx, ny) = q.na_chapa(CANECO_X - FITA, CANECO_Y - FITA);
    let no_caneco = |t: &Trecho| {
        let c = t.caixa;
        c[0] > cx - 17_500 && c[2] < cx + 17_500 && c[1] > cy - 17_500 && c[3] < cy + 17_500
    };
    t[i] = mudar(&t[i], no_caneco, |l| {
        com_pontos(l, |x, y| (x - cx + nx, y - cy + ny))
    });
    acusa(&t, &["Porta: furo Ø35 × 12.5"]);
}

/// M2: o rasgo com um dente de 0,2 mm para fora, e depois para dentro, longe das pontas e do meio. O
/// programa dá duas voltas no fundo do rasgo: o dente vai nas duas, senão a segunda tira o que a primeira
/// deixou.
#[test]
fn dente_na_borda_do_rasgo_e_acusado() {
    let original = textos(&PEQUENO, true);
    let linhas: Vec<&str> = original[0].lines().collect();
    // As passadas compridas no fundo do rasgo, ao longo de X.
    let passadas: Vec<_> = (1..linhas.len())
        .filter(|&i| {
            linhas[i].starts_with("G1") && linhas[i - 1..=i].iter().all(|l| l.contains("Z-8.000"))
        })
        .filter_map(|i| Some((i, ponto(linhas[i - 1])?, ponto(linhas[i])?)))
        .filter(|(_, a, b)| a.1 == b.1 && (a.0 - b.0).abs() > 500_000)
        .collect();
    let &(primeira, a, b) = passadas.first().expect("passada do rasgo");
    let trecho = trechos(&original[0])
        .into_iter()
        .find(|t| t.linhas.contains(&primeira))
        .expect("trecho");
    // As duas bordas do rasgo são feitas por passadas a 0,5 mm uma da outra.
    let para_fora = if a.1 == trecho.caixa[3] { 1 } else { -1 };
    let quarto = a.0 + (b.0 - a.0) / 4;
    let passo = (b.0 - a.0).signum() * 5_000;
    for (dente, erro) in [(200, "abre de"), (-200, "não é cortada")] {
        let mut novas: Vec<String> = linhas.iter().map(|l| l.to_string()).collect();
        let iguais = passadas.iter().filter(|p| (p.1, p.2) == (a, b));
        assert_eq!(iguais.clone().count(), 2, "as duas voltas");
        for &(i, ..) in iguais.rev() {
            let desvio = [
                (quarto, a.1),
                (quarto + passo, a.1 + para_fora * dente),
                (quarto + 2 * passo, a.1),
            ]
            .map(|(x, y)| format!("G1 {} Z-8.000 F6000", escrito(x, y)));
            novas.splice(i..i, desvio);
        }
        let mut t = original.clone();
        t[0] = novas.join("\n");
        acusa(&t, &["Lateral", "rasgo", "largura", erro]);
    }
}

/// M3: o fundo da gaveta 1 mm mais perto do fundo do móvel: entre os dois a fresa de 6 não cabe.
#[test]
fn pecas_perto_demais_sao_acusadas() {
    let (mut t, s) = textos_e_peca(344.6, 300.0, 6.0);
    let i = s.programa;
    t[i] = mudar(&t[i], contorno_de(&s), |l| {
        com_pontos(l, |x, y| (x, y - 1_000))
    });
    acusa(&t, &["só 5000 µm entre as peças"]);
}

/// M3: o fundo do móvel, que o gabarito não mede, 1 mm para dentro do refilo.
#[test]
fn peca_fora_da_area_util_e_acusada() {
    let (mut t, s) = textos_e_peca(604.0, 384.0, 6.0);
    let i = s.programa;
    t[i] = mudar(&t[i], contorno_de(&s), |l| {
        com_pontos(l, |x, y| (x - 1_000, y))
    });
    acusa(&t, &["peça fora da área útil"]);
}

/// M3: a fresa atravessa o fundo do móvel, que o gabarito não mede.
#[test]
fn corte_que_atravessa_a_peca_e_acusado() {
    let (mut t, s) = textos_e_peca(604.0, 384.0, 6.0);
    let i = s.programa;
    t[i] = com_mergulho(&t[i], s.x + s.lx / 2, s.y + s.ly / 2, s.fundo);
    acusa(&t, &["corte até o fundo dentro da peça"]);
}

/// M4: um furo de 3 mm na face de cima da travessa.
#[test]
fn travessa_furada_por_cima_e_acusada() {
    let (mut t, s) = textos_e_peca(370.0, 79.0, 15.0);
    let i = s.programa;
    t[i] = com_mergulho(&t[i], s.x + s.lx / 2, s.y + s.ly / 2, -3_000);
    acusa(&t, &["Travessa", "peça lisa cortada"]);
}

/// M5: a prateleira cortada duas vezes, e o fundo do móvel que não é cortado.
#[test]
fn peca_a_mais_ou_a_menos_e_acusada() {
    let (mut t, s) = textos_e_peca(368.0, 304.8, 15.0);
    let original = t.clone();
    let i = s.programa;
    // Na parte livre da chapa: nenhuma peça dela passa de y 735.
    t[i] = mudar(&t[i], contorno_de(&s), |l| {
        let mut v: Vec<String> = l.iter().map(|l| l.to_string()).collect();
        v.extend(com_pontos(l, |x, y| (x, y + 400_000)));
        v
    });
    acusa(&t, &["sobra com a medida de Prateleira regulável"]);
    acusa(&t, &["sobraram 10 peças"]);

    let mut t = original;
    let (_, s) = textos_e_peca(604.0, 384.0, 6.0);
    let i = s.programa;
    t[i] = mudar(&t[i], contorno_de(&s), |_| vec![]);
    acusa(&t, &["sobraram 8 peças"]);
}

/// B1: um pino 0,02 mm fora do lugar, menos que uma célula da grade.
#[test]
fn furo_vinte_micrometros_fora_e_acusado() {
    let mut t = textos(&PEQUENO, true);
    let (nome, i, x, y) = conferir(&PEQUENO, &t).furos[0];
    let torto = t[i].replace(&escrito(x, y), &escrito(x + 20, y));
    assert_ne!(torto, t[i], "o furo está no texto");
    t[i] = torto;
    acusa(&t, &[nome, "furo Ø5 × 11", "o centro está a"]);
}

/// B2: o canto do contorno no sentido contrário, três quartos de volta por dentro da peça.
#[test]
fn canto_no_sentido_contrario_e_acusado() {
    let (mut t, s) = textos_e_peca(604.0, 384.0, 6.0);
    let i = s.programa;
    t[i] = mudar(&t[i], contorno_de(&s), |l| {
        l.iter().map(|l| l.replace("G2 ", "G3 ")).collect()
    });
    acusa(&t, &["contorno", "arco de canto de 270°"]);
}

/// B4: a ferramenta desce em rápido abaixo do topo antes de se saber em que X e Y está.
#[test]
#[should_panic(expected = "rápido abaixo do topo sem posição conhecida")]
fn rapido_fundo_sem_posicao_e_recusado() {
    ler_programa("G21\nG17\nG90\nM6 T1\nG43 H1\nS18000 M3\nG0 Z-5.000\nG0 X10.000 Y10.000\nM30");
}
