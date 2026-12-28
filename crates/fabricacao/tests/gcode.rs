//! O G-code de ponta a ponta: do projeto ao programa pronto, relido pelo conferidor e executado no
//! simulador de remoção. O que se compara é o material que sai da chapa com a **peça** (medida de fora,
//! fundo de rasgo e rebaixo, diâmetro e fundo de furo), e não com a trajetória.

mod comum;

use comum::simulador::Grade;
use comum::{mm, projeto_com_ferragem, projeto_de_pecas_com_usinagens, projeto_de_uma_peca};
use fabricacao::conferidor::{Conferido, Divergencia, ParaConferir, TrechoLido, conferir};
use fabricacao::maquina::{
    ConfigGcode, ConfigMaquina, EixoDaMesa, ModoDosArcos, SentidoDoCorte, ZeroZ,
};
use fabricacao::perfil::{Canto, ConfigNesting};
use fabricacao::trajetoria::{
    Movimento, TipoDeOperacao, TrajetoriaDaChapa, trajetorias_do_projeto,
};
use fabricacao::{
    ArquivoDeMaquina, ChapaDoPlano, Nivel, Perfil, SaidaGcode, Saidas, chave_do_aviso,
    gcode_do_projeto, ler_arquivo_de_maquina,
};
use modelo::{Face, Material, Medida, OrigemUsinagem, Ponto2, Projeto, TipoMaterial, Usinagem};
use proptest::prelude::*;

const CANTOS: [Canto; 4] = [
    Canto::InferiorEsquerdo,
    Canto::InferiorDireito,
    Canto::SuperiorEsquerdo,
    Canto::SuperiorDireito,
];

/// Mesa e dialeto de um caso.
#[derive(Clone, Copy, Debug)]
struct Caso {
    origem: Canto,
    eixo: EixoDaMesa,
    zero_z: ZeroZ,
    arcos: ModoDosArcos,
    casas: u8,
}

const SIMPLES: Caso = Caso {
    origem: Canto::InferiorEsquerdo,
    eixo: EixoDaMesa::X,
    zero_z: ZeroZ::TopoDaChapa,
    arcos: ModoDosArcos::CentroRelativo,
    casas: 3,
};

/// Todas as combinações de mesa e dialeto: 4 cantos x 2 eixos x 2 zeros x 2 modos de arco x 2 casas.
fn todos_os_casos() -> Vec<Caso> {
    let mut casos = vec![];
    for origem in CANTOS {
        for eixo in [EixoDaMesa::X, EixoDaMesa::Y] {
            for zero_z in [ZeroZ::TopoDaChapa, ZeroZ::MesaDeSacrificio] {
                for arcos in [ModoDosArcos::CentroRelativo, ModoDosArcos::SoRetas] {
                    for casas in [2, 3] {
                        casos.push(Caso {
                            origem,
                            eixo,
                            zero_z,
                            arcos,
                            casas,
                        });
                    }
                }
            }
        }
    }
    casos
}

/// O cadastro dos testes de trajetória numa mesa de 3 x 3 m, com o dialeto genérico. A peça é pequena
/// (a pele e a volta que a solta entram no programa).
fn perfil(caso: Caso) -> Perfil {
    let mut p = fabricacao::perfis_de_fabrica().remove(2);
    p.plano.nesting = Some(ConfigNesting {
        diametro_da_fresa: None,
        folga: mm(0.0),
    });
    let mut m = comum::cadastro_de_maquina();
    m.mesa.tamanho_x = mm(3_000.0);
    m.mesa.tamanho_y = mm(3_000.0);
    m.mesa.origem = caso.origem;
    m.mesa.comprimento_da_chapa_em = caso.eixo;
    m.mesa.zero_z = caso.zero_z;
    let corte = m.corte.as_mut().expect("o cadastro de teste tem corte");
    corte.area_da_peca_pequena = 600;
    corte.pele = mm(1.0);
    let mut gcode = ConfigGcode::generico();
    gcode.arcos = caso.arcos;
    gcode.casas_decimais = caso.casas;
    m.gcode = Some(gcode);
    p.maquina = Some(m);
    p
}

fn maquina(p: &mut Perfil) -> &mut ConfigMaquina {
    p.maquina.as_mut().expect("o perfil de teste tem máquina")
}

fn gcode(p: &mut Perfil) -> &mut ConfigGcode {
    maquina(p).gcode.as_mut().expect("e o dialeto")
}

fn furo(x: f64, y: f64, diametro: f64, profundidade: f64, passante: bool) -> Usinagem {
    Usinagem::Furo {
        face: Face::Principal,
        x: mm(x),
        y: mm(y),
        diametro: mm(diametro),
        profundidade: mm(profundidade),
        passante,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    }
}

fn pontos(p: &[(f64, f64)]) -> Vec<Ponto2> {
    p.iter().map(|&(x, y)| Ponto2::novo(mm(x), mm(y))).collect()
}

fn retangulo((x0, y0, x1, y1): (f64, f64, f64, f64)) -> Vec<Ponto2> {
    pontos(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}

fn rasgo(de: (f64, f64), ate: (f64, f64), largura: f64, profundidade: f64) -> Usinagem {
    Usinagem::Rasgo {
        face: Face::Principal,
        de: Ponto2::novo(mm(de.0), mm(de.1)),
        ate: Ponto2::novo(mm(ate.0), mm(ate.1)),
        largura: mm(largura),
        profundidade: mm(profundidade),
        origem: OrigemUsinagem::Manual,
    }
}

fn rebaixo(caixa: (f64, f64, f64, f64), profundidade: f64) -> Usinagem {
    Usinagem::Rebaixo {
        face: Face::Principal,
        contorno: retangulo(caixa),
        profundidade: mm(profundidade),
        origem: OrigemUsinagem::Manual,
    }
}

fn recorte(contorno: Vec<Ponto2>) -> Usinagem {
    Usinagem::Recorte {
        contorno,
        origem: OrigemUsinagem::Manual,
        fita: None,
    }
}

// ---------------------------------------------------------------------------------------------
// A peça da prova
// ---------------------------------------------------------------------------------------------

/// Peça de 240 x 180 x 18 mm.
const PECA: (f64, f64) = (240.0, 180.0);
/// Furos: (x, y, diâmetro, fundo). Broca de 8, broca de 5 passante (18 mm mais 0,5) e a fresa em hélice.
const FUROS: [(f64, f64, f64, f64); 3] = [
    (30.0, 30.0, 8.0, -12.0),
    (30.0, 150.0, 5.0, -18.5),
    (205.0, 125.0, 35.0, -10.0),
];
/// Áreas retas: (x0, y0, x1, y1) e fundo. Rasgo de 10 mm, rebaixo e recorte interno.
const AREAS: [((f64, f64, f64, f64), f64); 3] = [
    ((60.0, 55.0, 180.0, 65.0), -6.0),
    ((60.0, 90.0, 110.0, 150.0), -5.0),
    ((130.0, 90.0, 170.0, 150.0), -18.5),
];

fn usinagens_da_prova() -> Vec<Usinagem> {
    vec![
        furo(30.0, 30.0, 8.0, 12.0, false),
        furo(30.0, 150.0, 5.0, 18.0, true),
        furo(205.0, 125.0, 35.0, 10.0, false),
        rasgo((60.0, 60.0), (180.0, 60.0), 10.0, 6.0),
        rebaixo(AREAS[1].0, 5.0),
        recorte(retangulo(AREAS[2].0)),
    ]
}

/// Duas peças na mesma chapa: a da prova e uma lisa.
fn projeto_da_prova() -> Projeto {
    projeto_de_pecas_com_usinagens(vec![usinagens_da_prova(), vec![]], PECA.0, PECA.1, 18.0)
}

/// Que altura a peça pronta tem no ponto (x, y) dela, em mm. `None` perto de uma parede (0,6 mm, a
/// célula da grade) ou de um canto interno, onde a fresa deixa o redondo dela.
fn altura_da_peca(com_usinagem: bool, x: f64, y: f64) -> Option<f64> {
    const MARGEM: f64 = 0.6;
    if !com_usinagem {
        return Some(0.0);
    }
    for (cx, cy, diametro, fundo) in FUROS {
        let d = (x - cx).hypot(y - cy) - diametro / 2.0;
        if d.abs() < MARGEM {
            return None;
        }
        if d < 0.0 {
            return Some(fundo);
        }
    }
    for ((x0, y0, x1, y1), fundo) in AREAS {
        let (dx, dy) = ((x0 - x).max(x - x1), (y0 - y).max(y - y1));
        let d = dx.max(dy);
        let no_canto = dx > -4.0 && dy > -4.0;
        if d.abs() < MARGEM || (d < 0.0 && no_canto) {
            return None;
        }
        if d < 0.0 {
            return Some(fundo);
        }
    }
    Some(0.0)
}

fn um(m: Medida) -> i64 {
    i64::from(m.um())
}

/// Executa os cortes lidos do texto e compara o que sobrou na chapa com as peças.
/// `usinada` é o número da peça que tem as usinagens da prova.
fn conferir_material(
    caso: Caso,
    chapa: &ChapaDoPlano,
    trechos: &[TrechoLido],
    perfil: &Perfil,
    usinada: &str,
) {
    let ferramentas = &perfil.maquina.as_ref().expect("máquina").ferramentas;
    let refilo = um(chapa.refilo);
    // As caixas das peças na chapa, em µm: canto e tamanho.
    let caixas: Vec<(i64, i64, i64, i64)> = chapa
        .pecas
        .iter()
        .map(|p| {
            let (x, y) = (refilo + um(p.x), refilo + um(p.y));
            (x, y, x + um(p.comprimento), y + um(p.largura))
        })
        .collect();
    let limite = caixas
        .iter()
        .fold((0, 0), |a, c| (a.0.max(c.2), a.1.max(c.3)));
    let mut grade = Grade::nova(limite.0 + 10_000, limite.1 + 10_000, 500);
    for t in trechos {
        let diametro = ferramentas
            .iter()
            .find(|f| f.posicao == t.ferramenta)
            .map(|f| um(f.diametro))
            .expect("ferramenta do cadastro");
        let (x, y, z) = t.inicio;
        // O primeiro ponto só diz de onde o corte parte.
        let partida = Movimento::Corte { x, y, z, avanco: 1 };
        grade.executar(&[partida, t.movimento], diametro);
    }
    // Dois passos do texto mais a célula da grade não mudam a altura: o fundo é plano.
    let folga = if caso.casas == 2 { 0.011 } else { 0.002 };
    let (mut conferidas, mut erradas) = (0, vec![]);
    for (x, y, z) in grade.celulas() {
        // A distância à peça mais próxima: negativa dentro dela.
        let (distancia, k) = caixas
            .iter()
            .enumerate()
            .map(|(k, c)| {
                let (dx, dy) = ((c.0 - x).max(x - c.2) as f64, (c.1 - y).max(y - c.3) as f64);
                let fora = dx.max(0.0).hypot(dy.max(0.0));
                (if fora > 0.0 { fora } else { dx.max(dy) }, k)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .expect("a chapa tem peça");
        let distancia = distancia / 1_000.0;
        let esperado = if distancia < -0.6 {
            let (c, p) = (caixas[k], &chapa.pecas[k]);
            let (dx, dy) = ((x - c.0) as f64 / 1e3, (y - c.1) as f64 / 1e3);
            // Peça girada 90° anti-horário: na chapa, dx = largura - y e dy = x.
            let (px, py) = if p.girada {
                (dy, PECA.1 - dx)
            } else {
                (dx, dy)
            };
            altura_da_peca(p.numero == usinada, px, py)
        } else if distancia > 0.6 && distancia < 5.4 {
            // A fresa de 6 passa por fora, até meio milímetro abaixo da chapa.
            Some(-18.5)
        } else if distancia > 6.6 {
            Some(0.0)
        } else {
            None
        };
        if let Some(esperado) = esperado {
            conferidas += 1;
            let lido = z as f64 / 1e3;
            if (lido - esperado).abs() > folga {
                erradas.push((x as f64 / 1e3, y as f64 / 1e3, lido, esperado));
            }
        }
    }
    assert!(conferidas > 300_000, "conferiu só {conferidas} células");
    assert!(
        erradas.is_empty(),
        "{caso:?}: {} células erradas (x, y, lido, esperado): {:?}",
        erradas.len(),
        &erradas[..erradas.len().min(8)]
    );
}

// ---------------------------------------------------------------------------------------------
// Do projeto ao programa relido
// ---------------------------------------------------------------------------------------------

fn codigos(s: &SaidaGcode) -> Vec<&str> {
    s.verificacoes.iter().map(|v| v.codigo).collect()
}

/// Só os códigos do G-code (os da trajetória e da exportação têm os testes deles).
fn codigos_do_gcode(s: &SaidaGcode) -> Vec<&str> {
    codigos(s)
        .into_iter()
        .filter(|c| {
            [
                "PF003", "PF004", "FB023", "IN002", "IN003", "GC001", "GC002",
            ]
            .contains(c)
        })
        .collect()
}

fn reler(
    texto: &str,
    trajetoria: &TrajetoriaDaChapa,
    chapa: &ChapaDoPlano,
    perfil: &Perfil,
) -> Result<Conferido, Vec<Divergencia>> {
    let m = perfil.maquina.as_ref().expect("máquina");
    let g = m.gcode.as_ref().expect("dialeto");
    conferir(&ParaConferir {
        texto,
        operacoes: &trajetoria.operacoes,
        mesa: &m.mesa,
        ferramentas: &m.ferramentas,
        comprimento: um(chapa.comprimento),
        largura: um(chapa.largura),
        espessura: um(chapa.espessura),
        passar: 500,
        altura_de_troca: um(g.altura_de_troca),
        casas: g.casas_decimais,
        troca_so_com_t: g.troca_so_com_t,
    })
}

/// O texto do arquivo único do projeto.
fn texto_unico(s: &SaidaGcode) -> String {
    assert_eq!(s.arquivos.len(), 1, "{:?}", s.verificacoes);
    let bytes = s.arquivos.values().next().expect("um arquivo").clone();
    String::from_utf8(bytes).expect("texto")
}

#[test]
fn o_material_que_sai_da_chapa_e_o_da_peca() {
    let projeto = projeto_da_prova();
    let casos = [
        SIMPLES,
        Caso {
            origem: Canto::SuperiorDireito,
            eixo: EixoDaMesa::Y,
            zero_z: ZeroZ::MesaDeSacrificio,
            casas: 2,
            ..SIMPLES
        },
        Caso {
            origem: Canto::InferiorDireito,
            eixo: EixoDaMesa::Y,
            arcos: ModoDosArcos::SoRetas,
            ..SIMPLES
        },
        Caso {
            origem: Canto::SuperiorEsquerdo,
            zero_z: ZeroZ::MesaDeSacrificio,
            arcos: ModoDosArcos::SoRetas,
            casas: 2,
            ..SIMPLES
        },
    ];
    for caso in casos {
        let p = perfil(caso);
        let saida = gcode_do_projeto(&projeto, &p);
        let texto = texto_unico(&saida);
        let t = trajetorias_do_projeto(&projeto, &p);
        let chapa = &t.plano.as_ref().expect("plano").chapas[0];
        assert_eq!(chapa.pecas.len(), 2, "as duas peças na mesma chapa");
        let lido = reler(&texto, &t.chapas[0], chapa, &p).expect("o conferidor aceita");
        let usinada = &t.chapas[0]
            .operacoes
            .iter()
            .find(|o| o.tipo == TipoDeOperacao::Rasgo)
            .expect("a peça da prova tem rasgo")
            .peca;
        conferir_material(caso, chapa, &lido.trechos, &p, usinada);
        assert!(texto.contains("soltar pele"), "a prova passa pela pele");
        assert_eq!(
            texto.contains("G2 X") && texto.contains("G3 X"),
            caso.arcos == ModoDosArcos::CentroRelativo,
            "os dois sentidos de arco, ou nenhum"
        );
    }
}

/// O conferidor roda dentro de `gcode_do_projeto`: o arquivo que sai já passou por ele. E o dialeto
/// genérico não gera aviso dele: só o de programa não validado.
#[test]
fn todas_as_mesas_e_dialetos_saem_sem_aviso_do_conferidor() {
    let projeto = projeto_da_prova();
    let casos = todos_os_casos();
    assert_eq!(casos.len(), 64);
    for caso in casos {
        let s = gcode_do_projeto(&projeto, &perfil(caso));
        assert_eq!(
            codigos_do_gcode(&s),
            ["GC002"],
            "{caso:?}: {:?}",
            s.verificacoes
        );
        assert_eq!(
            s.arquivos.keys().collect::<Vec<_>>(),
            ["cnc/chapa-01-NAO-VALIDADO.nc"]
        );
        assert!(s.arquivos.values().all(|b| b.is_ascii()));
    }
}

#[test]
fn mesma_entrada_da_os_mesmos_bytes() {
    let p = perfil(SIMPLES);
    let projeto = projeto_da_prova();
    let a = gcode_do_projeto(&projeto, &p);
    assert!(!a.arquivos.is_empty());
    assert!(a == gcode_do_projeto(&projeto, &p));
}

// ---------------------------------------------------------------------------------------------
// Mutação do programa de verdade
// ---------------------------------------------------------------------------------------------

/// Cada estrago no programa que o gerador escreveu tem de ser recusado. A última linha com X é a do
/// estacionamento (`G0 X0 Y0`), que não corta nada: ela não entra.
#[test]
fn estragos_no_programa_de_verdade_sao_todos_recusados() {
    let projeto = projeto_de_uma_peca(usinagens_da_prova(), PECA.0, PECA.1, 18.0);
    let p = perfil(SIMPLES);
    let texto = texto_unico(&gcode_do_projeto(&projeto, &p));
    let t = trajetorias_do_projeto(&projeto, &p);
    let chapa = &t.plano.as_ref().expect("plano").chapas[0];
    let aceito = |texto: &str| reler(texto, &t.chapas[0], chapa, &p).is_ok();
    assert!(aceito(&texto), "o programa sem estrago passa");

    let linhas: Vec<&str> = texto.lines().collect();
    let sem = |i: usize| {
        let mut l = linhas.clone();
        l.remove(i);
        l.join("\r\n") + "\r\n"
    };
    let com = |i: usize, nova: &str| {
        let mut l = linhas.clone();
        l[i] = nova;
        l.join("\r\n") + "\r\n"
    };
    let mais_um_decimo = |linha: &str| -> Option<String> {
        let inicio = linha.find(" X")? + 2;
        let fim = inicio + linha[inicio..].find(' ').unwrap_or(linha.len() - inicio);
        let x: f64 = linha[inicio..fim].parse().ok()?;
        Some(format!(
            "{}{:.3}{}",
            &linha[..inicio],
            x + 0.1,
            &linha[fim..]
        ))
    };
    let estacionamento = linhas
        .iter()
        .rposition(|l| l.contains(" X"))
        .expect("tem X");
    assert_eq!(linhas[estacionamento], "G0 X0 Y0");

    let primeiro_corte = linhas
        .iter()
        .position(|l| l.starts_with("G1 "))
        .expect("tem corte");
    let mut feitos = [0usize; 5];
    let mut passaram = vec![];
    for (i, linha) in linhas.iter().enumerate() {
        let corte = ["G1 ", "G2 ", "G3 "].iter().any(|g| linha.starts_with(g));
        if corte {
            feitos[0] += 1;
            if aceito(&sem(i)) {
                passaram.push(format!("sem a linha {}: {linha}", i + 1));
            }
        }
        let trocada = match linha.get(..3) {
            Some("G2 ") => Some(linha.replacen("G2", "G3", 1)),
            Some("G3 ") => Some(linha.replacen("G3", "G2", 1)),
            _ => None,
        };
        if let Some(nova) = trocada {
            feitos[1] += 1;
            if aceito(&com(i, &nova)) {
                passaram.push(format!("arco trocado na linha {}: {linha}", i + 1));
            }
        }
        if i != estacionamento
            && let Some(nova) = mais_um_decimo(linha)
        {
            feitos[2] += 1;
            if aceito(&com(i, &nova)) {
                passaram.push(format!("X + 0,1 na linha {}: {linha}", i + 1));
            }
        }
        // Subida seguida de outra maior no mesmo lugar (à altura segura e logo à de troca): sem a
        // primeira, a ferramenta faz o mesmo caminho.
        let z = |l: &str| l.strip_prefix("G0 Z")?.parse::<f64>().ok();
        let inutil = z(linha).zip(linhas.get(i + 1).and_then(|l| z(l)));
        let inutil = inutil.is_some_and(|(esta, seguinte)| seguinte >= esta);
        if linha.starts_with("G0 Z") && !inutil {
            feitos[3] += 1;
            if aceito(&sem(i)) {
                passaram.push(format!("sem a subida da linha {}: {linha}", i + 1));
            }
        }
        if linha.starts_with("G43 ") || *linha == "M30" || (*linha == "M5" && i > primeiro_corte) {
            feitos[4] += 1;
            if aceito(&sem(i)) {
                passaram.push(format!("sem a linha {}: {linha}", i + 1));
            }
        }
    }
    assert!(passaram.is_empty(), "{passaram:#?}");
    println!(
        "estragos (corte, arco, X, G0 Z, G43 e M5 e M30): {feitos:?} em {} linhas",
        linhas.len()
    );
    assert!(feitos.iter().all(|n| *n >= 10), "{feitos:?}");
}

// ---------------------------------------------------------------------------------------------
// Peças ao acaso
// ---------------------------------------------------------------------------------------------

/// Uma usinagem numa casa da peça: a peça tem 3 x 2 casas de 100 x 100 mm, e cada uma leva até uma.
fn usinagem_na_casa(tipo: u8, casa: usize, a: f64, b: f64, fundo: f64) -> Option<Usinagem> {
    let (x, y) = ((casa % 3) as f64 * 100.0, (casa / 3) as f64 * 100.0);
    let meio = (x + 50.0, y + 50.0);
    match tipo {
        0 => Some(furo(x + a, y + b, 8.0, fundo, false)),
        1 => Some(furo(x + a, y + b, 5.0, 18.0, true)),
        // De 12,5 a 60 mm: hélice.
        2 => Some(furo(meio.0, meio.1, 12.5 + a * 0.67, fundo, a > 50.0)),
        3 => Some(rasgo(
            (x + 12.0, y + 20.0),
            (x + a.max(30.0), y + b.max(20.0)),
            8.0 + (a / 20.0).floor(),
            fundo,
        )),
        4 => Some(rebaixo(
            (x + 10.0, y + 10.0, x + 20.0 + a, y + 20.0 + b),
            fundo,
        )),
        5 => Some(recorte(retangulo((
            x + 10.0,
            y + 10.0,
            x + 20.0 + a,
            y + 20.0 + b,
        )))),
        // De 12,1 a 12,7 mm: hélice de décimos de milímetro, onde o arredondamento pesa.
        7 => Some(furo(meio.0, meio.1, 12.0 + a / 100.0, fundo, false)),
        6 => {
            // Recorte redondo, de polígono com muitos lados.
            let raio = 8.0 + a / 3.0;
            let volta: Vec<(f64, f64)> = (0..40)
                .map(|k| f64::from(k) / 40.0 * std::f64::consts::TAU)
                .map(|t| (meio.0 + raio * t.cos(), meio.1 + raio * t.sin()))
                .collect();
            Some(recorte(pontos(&volta)))
        }
        _ => None,
    }
}

prop_compose! {
    fn peca_ao_acaso()(
        casas in proptest::collection::vec((0u8..9, 12.0f64..70.0, 12.0f64..70.0, 1.0f64..16.0), 6),
        chanfro in proptest::option::of((10.0f64..90.0, 10.0f64..90.0)),
    ) -> Vec<Usinagem> {
        let mut us: Vec<Usinagem> = casas
            .iter()
            .enumerate()
            .filter_map(|(i, &(tipo, a, b, fundo))| {
                // A casa do canto de cima e da direita é a do chanfro.
                (i != 5 || chanfro.is_none()).then(|| usinagem_na_casa(tipo, i, a, b, fundo))?
            })
            .collect();
        if let Some((a, b)) = chanfro {
            us.push(recorte(pontos(&[(300.0 - a, 200.0), (300.0, 200.0 - b), (300.0, 200.0)])));
        }
        us
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 32,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// Todo projeto que tem trajetória tem G-code, aceito pelo conferidor e sem aviso dele.
    #[test]
    fn projeto_com_trajetoria_tem_gcode_aceito(
        pecas in proptest::collection::vec(peca_ao_acaso(), 1..4),
        caso in proptest::sample::select(todos_os_casos()),
        rampa in 1.0f64..120.0,
        passo_lateral in 10u8..=50,
        concordante in any::<bool>(),
        pequena in proptest::sample::select(vec![0u32, 60, 1_000]),
        alivio in any::<bool>(),
    ) {
        let projeto = projeto_de_pecas_com_usinagens(pecas, 300.0, 200.0, 18.0);
        let mut p = perfil(caso);
        if alivio {
            p.usinagem.alivio_de_canto = Some(mm(6.0));
        }
        let corte = maquina(&mut p).corte.as_mut().expect("corte");
        corte.comprimento_da_rampa = mm(rampa);
        corte.passo_lateral = passo_lateral;
        corte.area_da_peca_pequena = pequena;
        if !concordante {
            corte.sentido = fabricacao::maquina::SentidoDoCorte::Discordante;
        }
        let t = trajetorias_do_projeto(&projeto, &p);
        prop_assume!(!t.chapas.is_empty());
        let s = gcode_do_projeto(&projeto, &p);
        prop_assert_eq!(codigos_do_gcode(&s), ["GC002"], "{:?}", s.verificacoes);
        prop_assert_eq!(s.arquivos.len(), t.chapas.len());
    }
}

// ---------------------------------------------------------------------------------------------
// Descida em curva feita com retas
// ---------------------------------------------------------------------------------------------

/// Descida, em mm de curva, que o gerador faz em duas retas e o conferidor já recusou por engano.
const RAMPA_INGREME: f64 = 1.435_540_714_152_700_1;

/// Um furo sozinho numa peça de 300 x 200 x 18, em retas, descendo cada passada em `rampa` mm de curva.
fn furo_em_retas(
    furo: Usinagem,
    mesa: Caso,
    rampa: f64,
    sentido: SentidoDoCorte,
) -> (Projeto, Perfil) {
    let projeto = projeto_de_uma_peca(vec![furo], 300.0, 200.0, 18.0);
    let mut p = perfil(Caso {
        arcos: ModoDosArcos::SoRetas,
        ..mesa
    });
    let corte = maquina(&mut p).corte.as_mut().expect("corte");
    corte.comprimento_da_rampa = mm(rampa);
    corte.passo_lateral = 10;
    corte.area_da_peca_pequena = 0;
    corte.sentido = sentido;
    (projeto, p)
}

/// O furo passante de 54,019 mm: a ferramenta desce 4,625 mm por passada.
fn furo_grande_em_retas(casas: u8, rampa: f64, sentido: SentidoDoCorte) -> (Projeto, Perfil) {
    let mesa = Caso {
        origem: Canto::SuperiorDireito,
        eixo: EixoDaMesa::Y,
        casas,
        ..SIMPLES
    };
    furo_em_retas(furo(150.0, 50.0, 54.019, 18.0, true), mesa, rampa, sentido)
}

/// Descida curta e íngreme: arredondar o X e o Y do fim em meio passo muda o Z esperado em mais que o
/// próprio arredondamento do Z. O programa está certo e tem de sair. São entradas que o teste de peças
/// ao acaso achou, a segunda na CI de 25/12/2026.
#[test]
fn descida_curta_e_ingreme_em_retas_tem_gcode_aceito() {
    let mesa = Caso {
        zero_z: ZeroZ::MesaDeSacrificio,
        casas: 2,
        ..SIMPLES
    };
    let pequeno = furo(250.0, 50.0, 12.242, 13.326, false);
    for (projeto, p) in [
        furo_grande_em_retas(2, RAMPA_INGREME, SentidoDoCorte::Discordante),
        furo_em_retas(
            pequeno,
            mesa,
            1.044_992_811_660_31,
            SentidoDoCorte::Discordante,
        ),
    ] {
        let s = gcode_do_projeto(&projeto, &p);
        assert_eq!(codigos_do_gcode(&s), ["GC002"], "{:?}", s.verificacoes);
    }
}

/// A folga do fim da descida não esconde erro no caminho: o Z do ponto do meio da primeira descida,
/// mexido em 3 passos do texto com 2 casas (10 com 3 casas), é recusado, na íngreme e na suave.
#[test]
fn z_errado_no_meio_da_descida_em_retas_e_recusado() {
    use SentidoDoCorte::{Concordante, Discordante};
    for (casas, rampa, sentido, desvio) in [
        (2, RAMPA_INGREME, Discordante, 0.03),
        (2, RAMPA_INGREME, Concordante, 0.03),
        (3, RAMPA_INGREME, Discordante, 0.01),
        (2, 120.0, Discordante, 0.03),
    ] {
        let caso = format!("{casas} casas, rampa {rampa}, {sentido:?}");
        let (projeto, p) = furo_grande_em_retas(casas, rampa, sentido);
        let texto = texto_unico(&gcode_do_projeto(&projeto, &p));
        let t = trajetorias_do_projeto(&projeto, &p);
        let chapa = &t.plano.as_ref().expect("plano").chapas[0];
        let linhas: Vec<&str> = texto.lines().collect();
        let com_z = |z: &str| {
            linhas
                .iter()
                .position(|l| l.starts_with("G1 ") && l.contains(z))
                .expect("a linha da descida")
        };
        // Entre o ponto de partida, no topo, e o fim da descida, a 4,625 mm.
        let (topo, fundo) = if casas == 2 {
            (com_z(" Z0.00 "), com_z(" Z-4.63 "))
        } else {
            (com_z(" Z0.000 "), com_z(" Z-4.625 "))
        };
        assert!(fundo - topo >= 2, "a descida tem ponto no meio");
        let meio = (topo + fundo) / 2;
        let inicio = linhas[meio].find(" Z").expect("tem Z") + 2;
        let fim = inicio + linhas[meio][inicio..].find(' ').expect("tem F");
        let z: f64 = linhas[meio][inicio..fim].parse().expect("número");
        let com_desvio = |d: f64| {
            let nova = format!(
                "{}{:.*}{}",
                &linhas[meio][..inicio],
                usize::from(casas),
                z + d,
                &linhas[meio][fim..]
            );
            let mut l = linhas.clone();
            l[meio] = &nova;
            reler(&(l.join("\r\n") + "\r\n"), &t.chapas[0], chapa, &p)
        };
        assert!(com_desvio(0.0).is_ok(), "{caso}: sem desvio passa");
        for d in [desvio, -desvio] {
            let erros = com_desvio(d).err().unwrap_or_default();
            assert!(
                erros
                    .iter()
                    .any(|e| e.linha == meio + 1 && e.mensagem.contains("deveria descer por igual")),
                "{caso}, desvio {d}: {erros:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Os códigos
// ---------------------------------------------------------------------------------------------

/// A mensagem da única verificação com esse código.
fn mensagem<'a>(s: &'a SaidaGcode, codigo: &str) -> &'a str {
    let achadas: Vec<_> = s
        .verificacoes
        .iter()
        .filter(|v| v.codigo == codigo)
        .collect();
    assert_eq!(achadas.len(), 1, "{codigo}: {:?}", s.verificacoes);
    &achadas[0].mensagem
}

/// Recusado só com esse código do G-code, sem arquivo e sem bloquear as outras saídas.
fn recusado<'a>(s: &'a SaidaGcode, codigo: &str) -> &'a str {
    assert!(s.arquivos.is_empty(), "{codigo}: saiu arquivo");
    assert_eq!(codigos_do_gcode(s), [codigo], "{:?}", s.verificacoes);
    let v = s
        .verificacoes
        .iter()
        .find(|v| v.codigo == codigo)
        .expect("achado");
    assert_eq!(v.nivel, Nivel::Erro);
    assert_eq!(v.bloqueia, Saidas::SO_GCODE);
    mensagem(s, codigo)
}

#[test]
fn sem_trajetoria_vem_so_o_que_ela_achou() {
    // Ferragem sem conferência: a trava FB009 segura a usinagem, e não há programa.
    let p = perfil(SIMPLES);
    let sem = projeto_com_ferragem(false);
    let s = gcode_do_projeto(&sem, &p);
    assert!(s.arquivos.is_empty());
    assert!(codigos(&s).contains(&"FB009"), "{:?}", s.verificacoes);
    assert_eq!(
        s.verificacoes,
        trajetorias_do_projeto(&sem, &p).verificacoes
    );
    // A mesma ferragem conferida sai.
    assert_eq!(
        gcode_do_projeto(&projeto_com_ferragem(true), &p)
            .arquivos
            .len(),
        1
    );
}

#[test]
fn sem_o_dialeto_e_pf003_e_a_trajetoria_nao_muda() {
    let projeto = projeto_da_prova();
    let com = perfil(SIMPLES);
    let mut sem = com.clone();
    maquina(&mut sem).gcode = None;
    let s = gcode_do_projeto(&projeto, &sem);
    assert!(recusado(&s, "PF003").contains("maquina.gcode"));
    // Ter ou não o dialeto não muda o plano, a trajetória nem as verificações dela.
    let t = trajetorias_do_projeto(&projeto, &sem);
    assert_eq!(t, trajetorias_do_projeto(&projeto, &com));
    assert_eq!(s.verificacoes[..t.verificacoes.len()], t.verificacoes[..]);
    // E as travas da exportação não passam a pedir nada.
    assert_eq!(
        fabricacao::verificar_exportacao(&projeto, &sem),
        fabricacao::verificar_exportacao(&projeto, &com)
    );
}

#[test]
fn varias_ferramentas_sem_troca_automatica_e_pf004() {
    let mut p = perfil(SIMPLES);
    maquina(&mut p).troca_automatica = false;
    let s = gcode_do_projeto(&projeto_da_prova(), &p);
    let m = recusado(&s, "PF004");
    assert!(
        m.contains("chapa 1") && m.contains("um arquivo por ferramenta"),
        "{m}"
    );
    // Uma ferramenta só não precisa de troca automática.
    let lisa = projeto_de_uma_peca(vec![], 240.0, 180.0, 18.0);
    let s = gcode_do_projeto(&lisa, &p);
    assert_eq!(codigos_do_gcode(&s), ["GC002"]);
    assert_eq!(texto_unico(&s).matches("M6 T").count(), 1);
}

#[test]
fn uma_chapa_com_erro_segura_todas() {
    // Uma peça de 2000 x 1500 por chapa; só a primeira tem furo, e a máquina não troca sozinha.
    let pecas = vec![vec![furo(100.0, 100.0, 8.0, 12.0, false)], vec![], vec![]];
    let projeto = projeto_de_pecas_com_usinagens(pecas, 2_000.0, 1_500.0, 18.0);
    let mut p = perfil(SIMPLES);
    assert_eq!(
        gcode_do_projeto(&projeto, &p)
            .arquivos
            .keys()
            .collect::<Vec<_>>(),
        [
            "cnc/chapa-01-NAO-VALIDADO.nc",
            "cnc/chapa-02-NAO-VALIDADO.nc",
            "cnc/chapa-03-NAO-VALIDADO.nc"
        ]
    );
    maquina(&mut p).troca_automatica = false;
    let s = gcode_do_projeto(&projeto, &p);
    recusado(&s, "PF004");
}

#[test]
fn arco_que_sai_da_mesa_no_meio_e_fb023() {
    // Peça em losango, com as pontas no meio de cada borda. Com refilo de 2,5 mm, a fresa de 6 dá a volta
    // nas pontas de baixo e da esquerda com o começo e o fim do arco dentro da mesa (a 0,7 e a 0,1 mm do
    // limite) e o meio dele em -0,5 mm.
    let ponta = vec![
        recorte(pontos(&[(0.0, 0.0), (100.0, 0.0), (0.0, 75.0)])),
        recorte(pontos(&[(100.0, 0.0), (200.0, 0.0), (200.0, 75.0)])),
        recorte(pontos(&[(200.0, 75.0), (200.0, 150.0), (100.0, 150.0)])),
        recorte(pontos(&[(100.0, 150.0), (0.0, 150.0), (0.0, 75.0)])),
    ];
    let com_refilo = |refilo: f64| {
        let mut projeto = projeto_de_uma_peca(ponta.clone(), 200.0, 150.0, 18.0);
        let materiais: Vec<_> = projeto.materiais().iter().map(|(id, _)| id).collect();
        projeto
            .transacao("refilo", |tx| {
                for id in materiais {
                    tx.alterar(id, |m: &mut Material| {
                        if let TipoMaterial::Chapa { refilo: r, .. } = &mut m.tipo {
                            *r = mm(refilo);
                        }
                    })?;
                }
                Ok(())
            })
            .expect("mudar o refilo");
        projeto
    };
    let p = perfil(SIMPLES);
    let estreito = com_refilo(2.5);
    assert!(
        !trajetorias_do_projeto(&estreito, &p).chapas.is_empty(),
        "a trajetória só olha as pontas do arco: {:?}",
        trajetorias_do_projeto(&estreito, &p).verificacoes
    );
    let s = gcode_do_projeto(&estreito, &p);
    let m = recusado(&s, "FB023");
    assert!(m.contains("chapa 1") && m.contains(" vai a -0.5 mm"), "{m}");
    assert_eq!(gcode_do_projeto(&com_refilo(3.0), &p).arquivos.len(), 1);
}

#[test]
fn modelo_que_faz_outra_coisa_e_in003() {
    let mut p = perfil(SIMPLES);
    gcode(&mut p).arco_horario = "G3 X{x} Y{y} Z{z} I{i} J{j} F{f}".to_owned();
    let s = gcode_do_projeto(&projeto_da_prova(), &p);
    let m = recusado(&s, "IN003");
    assert!(m.contains("chapa 1") && m.contains("linha "), "{m}");
}

/// Nome, mudança no dialeto genérico e motivo da recusa.
type ModeloPerigoso = (&'static str, fn(&mut ConfigGcode), &'static str);

/// Modelos que o conferidor tem de barrar.
fn modelos_perigosos() -> Vec<ModeloPerigoso> {
    fn l(itens: &[&str]) -> Vec<String> {
        itens.iter().map(|i| (*i).to_owned()).collect()
    }
    vec![
        (
            "fim com G49 e Z",
            |g| g.fim = l(&["G49", "G0 Z{z_de_troca}", "G0 X0 Y0", "M30"]),
            "sem o comprimento dela",
        ),
        (
            "troca com o Z antes do G43",
            |g| {
                g.troca = l(&["M6 T{t}", "G0 Z{z_de_troca}", "G43 H{t}", "S{rpm} M3"]);
            },
            "sem o comprimento dela",
        ),
        (
            "fim da ferramenta com G49 e Z",
            |g| g.fim_da_ferramenta = l(&["M5", "G49", "G0 Z{z_de_troca}"]),
            "sem o comprimento dela",
        ),
        (
            "início com G49 e Z",
            |g| g.inicio = l(&["G21", "G17", "G90", "G49", "G0 Z{z_de_troca}"]),
            "antes da primeira troca",
        ),
        (
            "nenhum M5 no fim",
            |g| {
                g.fim_da_ferramenta = vec![];
                g.troca.insert(0, "M5".to_owned());
            },
            "falta M5 antes do fim",
        ),
        (
            "desce logo depois da troca",
            |g| g.troca.push("G0 Z{z_seguro}".to_owned()),
            "sem se saber o X e o Y",
        ),
        (
            "vai baixo para a troca",
            |g| g.fim_da_ferramenta.push("G0 Z{z_seguro}".to_owned()),
            "abaixo da altura de troca",
        ),
        (
            "estaciona baixo",
            |g| g.fim.insert(0, "G0 Z{z_seguro}".to_owned()),
            "depois do último corte",
        ),
    ]
}

#[test]
fn modelo_perigoso_fora_do_corte_e_in003() {
    // As duas ferramentas: a broca e a fresa do contorno.
    let um_furo = vec![furo(100.0, 100.0, 8.0, 12.0, false)];
    let projeto = projeto_de_uma_peca(um_furo, 600.0, 400.0, 18.0);
    let mut p = perfil(SIMPLES);
    let bom = gcode_do_projeto(&projeto, &p);
    assert_eq!(codigos_do_gcode(&bom), ["GC002"]);
    assert_eq!(texto_unico(&bom).matches("M6 T").count(), 2);
    for (nome, mudar, motivo) in modelos_perigosos() {
        *gcode(&mut p) = ConfigGcode::generico();
        mudar(gcode(&mut p));
        let s = gcode_do_projeto(&projeto, &p);
        let m = recusado(&s, "IN003");
        assert!(m.contains(motivo), "{nome}: {m}");
    }
}

#[test]
fn varias_ferramentas_sem_g43_e_aviso() {
    let mut p = perfil(SIMPLES);
    gcode(&mut p).troca = vec!["M6 T{t}".to_owned(), "S{rpm} M3".to_owned()];
    let s = gcode_do_projeto(&projeto_da_prova(), &p);
    assert_eq!(codigos_do_gcode(&s), ["GC001", "GC002"]);
    let m = mensagem(&s, "GC001");
    assert!(m.contains("nenhum G43"), "{m}");
}

/// As chapas em que o conferidor deu o aviso `GC001` que tem esse trecho.
fn chapas_do_aviso(s: &SaidaGcode, trecho: &str) -> Vec<usize> {
    let v = s
        .verificacoes
        .iter()
        .find(|v| v.codigo == "GC001" && v.mensagem.contains(trecho))
        .unwrap_or_else(|| panic!("{trecho}: {:?}", s.verificacoes));
    let onde = &s.onde_dos_avisos[&chave_do_aviso(v)];
    onde.iter().map(|o| o.chapa).collect()
}

#[test]
fn m_desconhecido_e_gc001_uma_vez_com_as_chapas() {
    let duas = projeto_de_pecas_com_usinagens(vec![vec![], vec![]], 2_000.0, 1_500.0, 18.0);
    let mut p = perfil(SIMPLES);
    gcode(&mut p).inicio.push("M98 P1000".to_owned());
    let s = gcode_do_projeto(&duas, &p);
    assert_eq!(s.arquivos.len(), 2, "aviso não segura o programa");
    assert_eq!(codigos_do_gcode(&s), ["GC001", "GC002"]);
    let m = mensagem(&s, "GC001");
    assert!(m.contains("M98") && !m.contains("chapa"), "{m}");
    assert_eq!(chapas_do_aviso(&s, "M98"), [1, 2]);
    // Dois códigos são dois textos.
    gcode(&mut p).inicio.push("M99".to_owned());
    let s = gcode_do_projeto(&duas, &p);
    assert_eq!(codigos_do_gcode(&s), ["GC001", "GC001", "GC002"]);
}

#[test]
fn gc002_sai_uma_vez_por_exportacao_e_e_aviso() {
    let duas = projeto_de_pecas_com_usinagens(vec![vec![], vec![]], 2_000.0, 1_500.0, 18.0);
    let s = gcode_do_projeto(&duas, &perfil(SIMPLES));
    assert_eq!(s.arquivos.len(), 2);
    let m = mensagem(&s, "GC002");
    assert!(m.contains("no ar") && m.contains("sacrifício"), "{m}");
    let v = s.verificacoes.last().expect("a última");
    assert_eq!((v.codigo, v.nivel), ("GC002", Nivel::Aviso));
}

#[test]
fn o_nome_do_arquivo_usa_a_extensao_do_cadastro() {
    let mut p = perfil(SIMPLES);
    gcode(&mut p).extensao = "tap".to_owned();
    let s = gcode_do_projeto(&projeto_de_uma_peca(vec![], 240.0, 180.0, 18.0), &p);
    assert_eq!(
        s.arquivos.keys().collect::<Vec<_>>(),
        ["cnc/chapa-01-NAO-VALIDADO.tap"]
    );
}

/// Um M que o conferidor não conhece (o do vácuo, por exemplo) pode mover a máquina: no fim, o programa
/// tem de dizer o Z de novo depois dele, como manda `docs/especificacoes/saida-gcode.md`.
#[test]
fn m_de_vacuo_no_fim_pede_o_z_de_novo() {
    let projeto = projeto_de_uma_peca(vec![], 240.0, 180.0, 18.0);
    let com_fim = |fim: &[&str]| {
        let mut p = perfil(SIMPLES);
        gcode(&mut p).fim = fim.iter().map(|l| (*l).to_owned()).collect();
        gcode_do_projeto(&projeto, &p)
    };
    let s = com_fim(&["G0 X0 Y0", "M11", "M30"]);
    assert_eq!(codigos_do_gcode(&s), ["IN003"], "{:?}", s.verificacoes);
    // Parada no canto do zero, ela não pode descer à altura de corte: ali pode haver um batente.
    let s = com_fim(&["G0 X0 Y0", "M11", "G0 Z{z_seguro}", "M30"]);
    assert_eq!(codigos_do_gcode(&s), ["IN003"], "{:?}", s.verificacoes);
    for fim in [
        &["G0 X0 Y0", "M11", "G0 Z{z_de_troca}", "M30"][..],
        &["M11", "G0 G53 Z0", "G0 X0 Y0", "M30", "%"],
    ] {
        let s = com_fim(fim);
        assert_eq!(
            codigos_do_gcode(&s),
            ["GC001", "GC002"],
            "{:?}",
            s.verificacoes
        );
    }
}

/// A chave do "ciente" do aviso é o texto dele. Mudar o projeto (mais chapas, mais linhas, outras
/// ferramentas) não pode pedir a ciência de novo.
#[test]
fn gc001_nao_muda_com_o_projeto() {
    let mut p = perfil(SIMPLES);
    {
        let g = gcode(&mut p);
        g.inicio = vec!["G21 G90".to_owned(), "M10".to_owned()];
        g.troca = vec!["M6 T{t}".to_owned(), "S{rpm} M3".to_owned()];
        g.fim_da_ferramenta = vec!["M5".to_owned(), "M21".to_owned(), "G55".to_owned()];
        g.fim = ["M11", "G0 Z{z_de_troca}", "G0 X0 Y0", "M30"]
            .map(str::to_owned)
            .to_vec();
    }
    let furos = |n: usize| -> Vec<Usinagem> {
        (0..n)
            .map(|i| {
                furo(
                    100.0 + 50.0 * i as f64,
                    100.0,
                    [8.0, 5.0][i % 2],
                    12.0,
                    false,
                )
            })
            .collect()
    };
    let chaves = |pecas: Vec<Vec<Usinagem>>| {
        let n = pecas.len();
        let projeto = projeto_de_pecas_com_usinagens(pecas, 2_000.0, 1_500.0, 18.0);
        let s = gcode_do_projeto(&projeto, &p);
        assert_eq!(
            s.arquivos.len(),
            n,
            "uma peça por chapa: {:?}",
            s.verificacoes
        );
        assert_eq!(chapas_do_aviso(&s, "M11"), (1..=n).collect::<Vec<_>>());
        let avisos = s.verificacoes.iter().filter(|v| v.codigo == "GC001");
        let chaves: Vec<String> = avisos.map(chave_do_aviso).collect();
        assert_eq!(s.onde_dos_avisos.len(), chaves.len());
        chaves
    };
    let pequeno = chaves(vec![furos(1)]);
    // M10, M21, G55, M11, nenhum G43, G17 e os modos que faltam.
    assert_eq!(pequeno.len(), 7, "{pequeno:?}");
    let grande = chaves(vec![furos(6), furos(3), furos(2), furos(1)]);
    assert_eq!(grande, pequeno);
}

/// Nome, o modelo como a pessoa o monta, a saída que a mensagem tem de dizer e o modelo depois dela.
type RecusaComSaida = (
    &'static str,
    fn(&mut ConfigGcode),
    &'static [&'static str],
    fn(&mut ConfigGcode),
);

/// Quem monta o arquivo da máquina só tem a mensagem para se orientar: ela diz o que mudar, e mudar
/// aquilo resolve, na exportação e na importação.
#[test]
fn recusa_dos_ajustes_comuns_diz_a_saida() {
    fn l(itens: &[&str]) -> Vec<String> {
        itens.iter().map(|i| (*i).to_owned()).collect()
    }
    let casos: [RecusaComSaida; 6] = [
        (
            "T sozinho, com G43",
            |g| g.troca = l(&["T{t}", "G43 H{t}", "S{rpm} M3"]),
            &["foi pedida", "falta o M6", "ligue `troca_so_com_t`"],
            |g| g.troca_so_com_t = true,
        ),
        (
            "T sozinho, sem G43",
            |g| g.troca = l(&["T{t}", "S{rpm} M3"]),
            &["foi pedida", "falta o M6", "ligue `troca_so_com_t`"],
            |g| g.troca[0].push_str(" M6"),
        ),
        (
            "M6 com a T que já trocou",
            |g| {
                g.troca_so_com_t = true;
                g.troca = l(&["T{t}", "M6", "G43 H{t}", "S{rpm} M3"]);
            },
            &[
                "já entrou no fuso",
                "só tire o M6 se a T troca mesmo sozinha",
                "desligue `troca_so_com_t`",
            ],
            |g| g.troca_so_com_t = false,
        ),
        (
            "M11 antes do M30",
            |g| g.fim = l(&["G0 X0 Y0", "M11", "M30"]),
            &[
                "depois do M11 (linha ",
                "`G0 Z{z_de_troca}` logo depois dele",
            ],
            |g| g.fim.insert(2, "G0 Z{z_de_troca}".to_owned()),
        ),
        (
            "M11 antes de estacionar",
            |g| g.fim = l(&["M11", "G0 X0 Y0", "M30"]),
            &[
                "depois do M11 (linha ",
                "`G0 Z{z_de_troca}` logo depois dele",
            ],
            |g| g.fim.insert(1, "G0 Z{z_de_troca}".to_owned()),
        ),
        (
            "G91 G28 Z0",
            |g| g.fim_da_ferramenta = l(&["M5", "G91 G28 Z0", "G90"]),
            &["G91", "use `G0 G53 Z0`"],
            |g| g.fim_da_ferramenta = l(&["M5", "G0 G53 Z0", "G90"]),
        ),
    ];
    let um_furo = vec![furo(100.0, 100.0, 8.0, 12.0, false)];
    let projeto = projeto_de_uma_peca(um_furo, 600.0, 400.0, 18.0);
    let importar = |p: &Perfil| {
        let arquivo = ArquivoDeMaquina {
            nome: "Teste".to_owned(),
            fabricante: None,
            modelo: None,
            comando: None,
            observacoes: None,
            maquina: p.maquina.clone().expect("máquina"),
            exemplo_de_saida: None,
            avisos: vec![],
        };
        ler_arquivo_de_maquina(arquivo.para_json().as_bytes())
    };
    for (nome, mudar, saida, corrigir) in casos {
        let mut p = perfil(SIMPLES);
        mudar(gcode(&mut p));
        let s = gcode_do_projeto(&projeto, &p);
        let na_exportacao = recusado(&s, "IN003").to_owned();
        let na_importacao = importar(&p).expect_err(nome).to_string();
        for m in [na_exportacao, na_importacao] {
            for trecho in saida {
                assert!(m.contains(trecho), "{nome}: falta «{trecho}» em {m}");
            }
        }
        corrigir(gcode(&mut p));
        let s = gcode_do_projeto(&projeto, &p);
        assert_eq!(s.arquivos.len(), 1, "{nome}: {:?}", s.verificacoes);
        importar(&p).unwrap_or_else(|e| panic!("{nome}: {e}"));
    }
    // O G28 sozinho também.
    let mut p = perfil(SIMPLES);
    gcode(&mut p).fim_da_ferramenta.push("G28 Z0".to_owned());
    let s = gcode_do_projeto(&projeto, &p);
    let m = recusado(&s, "IN003");
    assert!(m.contains("G28") && m.contains("use `G0 G53 Z0`"), "{m}");
}
