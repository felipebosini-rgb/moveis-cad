//! Testes de `croqui::gestos`: o traço reconhecido vira apagar, janela, porta ou parede, e a porta e a
//! janela são gravadas numa transação só. Os traços são gerados na planta da parede (ao longo e na
//! normal), com tremor de semente fixa. Todo teste usa os pares reais (tolerância, encaixe) da tela: a
//! taxa de acerto por caso e par sai no relatório (`cargo test -- --nocapture`).

mod comum;

use comum::ESPESSURA;
use comum::{
    Cena, Quadro, Tremor, abertura, amostrar, arco, cena, com_tremor, corpo, invertido, na_planta,
    parede, porta_na_planta, pt,
};
use croqui::gestos::{Gesto, inserir, reconhecer};
use croqui::itens::Item;
use modelo::{
    Abertura, ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL, Fase, Historico, Id,
    LadoReferencia, Parede, PontoPlanta, Projeto, TipoAbertura,
};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

const ANGULOS: [f64; 4] = [0.0, 30.0, 90.0, 217.0];
const LADOS: [LadoReferencia; 3] = [
    LadoReferencia::Esquerdo,
    LadoReferencia::Centro,
    LadoReferencia::Direito,
];
/// Pares reais (tolerância, encaixe) da tela: 4 px e 18 px, com teto de 300 mm.
const PARES: [(f64, f64); 5] = [
    (5.0, 22.5),
    (20.0, 90.0),
    (40.0, 180.0),
    (60.0, 270.0),
    (100.0, 300.0),
];
const SEMENTES: u64 = 50;
/// Travessias completas que fazem um traço ser rabisco (o mesmo número de `croqui::gestos`).
const TRAVESSIAS_DO_RABISCO: usize = 5;
/// Sementes dos casos sem meta (10 a 20 tolerâncias, nicho sem lado reto): só a taxa vai à tabela.
const SEMENTES_SEM_META: u64 = 10;

/// Uma parede de 4000 mm a partir da origem, no ângulo `graus`; `invertida` troca início e fim.
fn cenario(graus: f64, lado: LadoReferencia, invertida: bool) -> (Cena, Id<Parede>, Quadro) {
    let mut c = cena();
    let a = graus.to_radians();
    let fim = pt(4000.0 * a.cos(), 4000.0 * a.sin());
    let (ini, fim) = if invertida {
        (fim, pt(0.0, 0.0))
    } else {
        (pt(0.0, 0.0), fim)
    };
    let id = parede(&mut c, ini, fim, lado);
    let w = c.projeto.paredes().obter(id).expect("parede");
    let q = Quadro::da_parede(w.inicio, w.fim);
    (c, id, q)
}

/// Faixa de um caso, pelo tamanho do desenho em tolerâncias (decisão 4 do diretor, 4ª rodada). A exigência de cada
/// faixa está em [`meta_com_tremor`].
#[derive(Clone, Copy, Debug, PartialEq)]
enum Faixa {
    /// Parede, ou gesto menor que 10 tolerâncias (que tem de dar `Parede`): 100% sem tremor e 98% com.
    Parede,
    /// De 10 a 20 tolerâncias: sem meta. A tabela mostra; um gesto não lido vira parede (com Desfazer).
    SemMeta,
    /// Gesto de 20 tolerâncias ou mais (e o rabisco de pontas redondas, que é definido em tolerâncias): 100%
    /// sem tremor e 98% com.
    Alta,
    /// Arco achatado de 20 tolerâncias ou mais, o caso-limite entre arco e parede: 100% sem tremor e 85% com.
    ArcoAchatado,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Forma {
    /// Retângulo sobre a parede, com `largura` ao longo dela.
    Janela {
        largura: f64,
    },
    /// Semicírculo de corda `corda` com as pontas na parede.
    PortaArco {
        corda: f64,
    },
    /// Segmento de círculo de corda `corda` e altura 0,4 da corda, pontas na parede.
    ArcoAchatado {
        corda: f64,
    },
    /// Símbolo do projetista: folha reta de `largura` e quarto de círculo. `desde_face`: a dobradiça
    /// fica na face da parede, não no eixo.
    PortaSimbolo {
        largura: f64,
        desde_face: bool,
    },
    /// Rabisco: zigue-zague de `passadas` passadas, cada uma de um lado da parede ao outro. `raio_em_tol` 0 são
    /// pontas vivas; maior que 0, cada ponta tem filete desse raio, em tolerâncias.
    Rabisco {
        passadas: usize,
        raio_em_tol: f64,
    },
    /// Nicho em U, com a boca de `w` mm e 600 mm de fundo.
    Nicho(f64),
    /// Nicho em U de cantos redondos: boca `largura`, raio `raio` e fundo `fundo` (mm).
    NichoRedondo {
        largura: f64,
        raio: f64,
        fundo: f64,
    },
    /// Armário 900 × 600 encostado na parede, com o contorno repassado `voltas` vezes (sem cruzar a parede).
    Armario {
        voltas: usize,
    },
    CantoV,
    SalaSobre,
    IdaEVolta,
    /// Ida em d = −30 e volta em d = +30, por 2000 mm ao longo da parede.
    IdaEVoltaLonga,
    Coluna,
    ComodoAtravessa,
    /// Divisória de 1500 mm nascendo na parede, repassada 5 vezes.
    DivisoriaRepassada,
    /// Passadas ao longo do corpo da parede (dentro dela), 5 vezes.
    AoLongoDoCorpo,
    /// Pilar 400 × 400 centrado no eixo.
    Pilar,
    /// Shaft 600 × 300 desde o eixo.
    Shaft,
    /// Cômodo 1500 × 700 centrado na parede.
    ComodoCentrado,
    /// Triângulo de janela (metade do retângulo), repassado duas vezes.
    TrianguloRepassado,
    /// Sala de 3000 × 3000 (500 a 3500 ao longo, ±1500) desenhada por cima da parede e repassada `voltas` vezes:
    /// cada volta atravessa a parede duas vezes e gira 360°.
    SalaRepassada {
        voltas: usize,
    },
    /// Corredor estreito de 1000 × 3000 (1000 a 2000 ao longo, ±1500) repassado `voltas` vezes.
    CorredorRepassado {
        voltas: usize,
    },
    /// Quarto de círculo sem a folha: começa na parede e termina à distância `largura` dela, sem voltar.
    QuartoSemFolha {
        largura: f64,
    },
    /// Parede que cruza outra, reforçada: `voltas` passadas sobre a mesma linha, de (960, ∓1500) a (1040, ±1500).
    /// Cada passada atravessa a parede sempre no mesmo lugar (ao longo ≈ 1000).
    CruzamentoReforcado {
        voltas: usize,
    },
    /// Sala 3000 × 3000 repassada `voltas` vezes, com as voltas pares e ímpares em sentidos contrários (a 2ª ao
    /// contrário): as travessias caem só nas duas pontas da sala.
    SalaAlternada {
        voltas: usize,
    },
    /// Rabisco com passo e altura irregulares (cada passo e cada altura variam até 50%, com a semente do desenho).
    /// Só a tabela: sem meta, a não ser a de trocar gesto por outro, que é zero.
    RabiscoIrregular {
        passadas: usize,
        semente: u64,
    },
}

impl Forma {
    fn nome(self) -> String {
        match self {
            Forma::Janela { largura } => {
                format!("janela (retângulo sobre a parede, {largura:.0} ao longo)")
            }
            Forma::PortaArco { corda } => {
                format!("porta (arco de {corda:.0} com as pontas na parede)")
            }
            Forma::ArcoAchatado { corda } => {
                format!(
                    "arco achatado ({corda:.0} por {:.0}, pontas na parede)",
                    0.4 * corda
                )
            }
            Forma::PortaSimbolo {
                largura,
                desde_face,
            } => format!(
                "símbolo do projetista, folha de {largura:.0}, {}",
                if desde_face {
                    "desde a face"
                } else {
                    "desde o eixo"
                }
            ),
            Forma::Rabisco {
                passadas,
                raio_em_tol,
            } => {
                if raio_em_tol > 0.0 {
                    format!(
                        "rabisco de {passadas} passadas, pontas redondas, raio {raio_em_tol:.0} x tol"
                    )
                } else {
                    format!("rabisco de {passadas} passadas, pontas vivas")
                }
            }
            Forma::Nicho(w) => format!("nicho em U de {w:.0} mm"),
            Forma::NichoRedondo {
                largura,
                raio,
                fundo,
            } => format!("nicho de cantos redondos {largura:.0}, raio {raio:.0}, fundo {fundo:.0}"),
            Forma::Armario { voltas } => {
                format!("armário 900 x 600 encostado, repassado {voltas} vezes")
            }
            Forma::CantoV => "canto em V".into(),
            Forma::SalaSobre => "sala desenhada por cima da parede".into(),
            Forma::IdaEVolta => "ida e volta sobre a parede (vertical)".into(),
            Forma::IdaEVoltaLonga => "ida e volta ao longo da parede (2000)".into(),
            Forma::Coluna => "coluna 300 x 300 encostada".into(),
            Forma::ComodoAtravessa => "cômodo pequeno que atravessa a parede".into(),
            Forma::DivisoriaRepassada => "divisória de 1500 repassada 5 vezes".into(),
            Forma::AoLongoDoCorpo => "passadas ao longo do corpo da parede".into(),
            Forma::Pilar => "pilar 400 x 400 no eixo".into(),
            Forma::Shaft => "shaft 600 x 300 desde o eixo".into(),
            Forma::ComodoCentrado => "cômodo 1500 x 700 centrado".into(),
            Forma::TrianguloRepassado => "triângulo de janela repassado 2 vezes".into(),
            Forma::SalaRepassada { voltas } => {
                format!("sala 3000 x 3000 por cima da parede, repassada {voltas} vezes")
            }
            Forma::CorredorRepassado { voltas } => {
                format!("corredor estreito 1000 x 3000, repassado {voltas} vezes")
            }
            Forma::QuartoSemFolha { largura } => {
                format!("quarto de círculo sem a folha ({largura:.0})")
            }
            Forma::CruzamentoReforcado { voltas } => {
                format!("parede que cruza outra, reforçada {voltas} vezes na mesma linha")
            }
            Forma::SalaAlternada { voltas } => {
                format!("sala 3000 x 3000 repassada {voltas} vezes, a 2ª ao contrário")
            }
            Forma::RabiscoIrregular { passadas, semente } => {
                format!(
                    "rabisco de {passadas} passadas, passo e altura irregulares, desenho {semente}"
                )
            }
        }
    }

    /// Esta forma é gesto (não parede)?
    fn e_gesto(self) -> bool {
        match self {
            Forma::Janela { .. }
            | Forma::PortaArco { .. }
            | Forma::ArcoAchatado { .. }
            | Forma::PortaSimbolo { .. } => true,
            Forma::Rabisco { passadas, .. } | Forma::RabiscoIrregular { passadas, .. } => {
                passadas >= TRAVESSIAS_DO_RABISCO
            }
            _ => false,
        }
    }

    /// Porta ou janela ou apagar, o que o gesto deve dar (`None` para parede).
    fn tipo_esperado(self) -> Option<&'static str> {
        match self {
            Forma::Janela { .. } => Some("janela"),
            Forma::PortaArco { .. } | Forma::ArcoAchatado { .. } | Forma::PortaSimbolo { .. } => {
                Some("porta")
            }
            Forma::Rabisco { passadas, .. } | Forma::RabiscoIrregular { passadas, .. }
                if passadas >= TRAVESSIAS_DO_RABISCO =>
            {
                Some("apagar")
            }
            _ => None,
        }
    }

    /// A medida do desenho que a regra mede: o vão da porta (corda ou folha) ou o ao longo da janela. `None`
    /// para o rabisco, que é definido em tolerâncias (altura e passo), e por isso tem sempre meta.
    fn tamanho(self) -> Option<f64> {
        match self {
            Forma::Janela { largura } => Some(largura),
            Forma::PortaArco { corda } | Forma::ArcoAchatado { corda } => Some(corda),
            Forma::PortaSimbolo { largura, .. } => Some(largura),
            _ => None,
        }
    }

    /// A faixa do caso: pelo tamanho em tolerâncias (ver [`Faixa`]). O rabisco não tem tamanho fixo: é definido em
    /// tolerâncias (altura e passo), então tem sempre meta.
    fn faixa(self, tol: f64) -> Faixa {
        if !self.e_gesto() {
            return Faixa::Parede;
        }
        match self.tamanho() {
            None => Faixa::Alta,
            Some(t) if t < 10.0 * tol => Faixa::Parede,
            Some(t) if t < 20.0 * tol => Faixa::SemMeta,
            Some(_) if matches!(self, Forma::ArcoAchatado { .. }) => Faixa::ArcoAchatado,
            Some(_) => Faixa::Alta,
        }
    }

    /// O caso tem meta? O nicho de cantos redondos só tem quando sobra lado reto (2 × raio menor que o fundo).
    /// Sem lado reto (2 × raio ≥ fundo) não há lado: a figura É um arco, e fica na tabela sem meta (decisão 5).
    fn tem_meta(self, tol: f64) -> bool {
        match self {
            Forma::NichoRedondo { raio, fundo, .. } => 2.0 * raio < fundo,
            Forma::RabiscoIrregular { .. } => false,
            _ => self.faixa(tol) != Faixa::SemMeta,
        }
    }

    /// Para a porta: a largura e a dobradiça (s, ao longo da parede) que o gesto deve dar.
    fn porta_esperada(self, traco_invertido: bool) -> Option<(f64, f64)> {
        match self {
            Forma::PortaArco { corda } | Forma::ArcoAchatado { corda } => Some((
                corda,
                if traco_invertido {
                    1000.0 + corda
                } else {
                    1000.0
                },
            )),
            Forma::PortaSimbolo { largura, .. } => Some((largura, 1000.0)),
            _ => None,
        }
    }
}

fn unitario(v: (f64, f64)) -> (f64, f64) {
    let n = v.0.hypot(v.1);
    (v.0 / n, v.1 / n)
}

/// Arco de `a` a `b` (em (s, d)) que passa a `altura` da corda, do lado de `d` positivo (`para_mais`)
/// ou do negativo. As pontas são exatas; a amostra é a cada 5 graus.
fn arco_entre(a: (f64, f64), b: (f64, f64), altura: f64, para_mais: bool) -> Vec<(f64, f64)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let c = dx.hypot(dy);
    let m = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let mut n = (-dy / c, dx / c);
    if (n.1 < 0.0) == para_mais {
        n = (-n.0, -n.1);
    }
    let apice = (m.0 + n.0 * altura, m.1 + n.1 * altura);
    let r = (c * c / 4.0 + altura * altura) / (2.0 * altura);
    let centro = (apice.0 - n.0 * r, apice.1 - n.1 * r);
    let ang = |p: (f64, f64)| (p.1 - centro.1).atan2(p.0 - centro.0);
    let (ta, tb, tm) = (ang(a), ang(b), ang(apice));
    let tau = std::f64::consts::TAU;
    let ccw = (tb - ta).rem_euclid(tau);
    let varredura = if (tm - ta).rem_euclid(tau) <= ccw {
        ccw
    } else {
        ccw - tau
    };
    // Número par de passos: o ápice (o meio do arco) cai numa amostra.
    let passos = 2 * ((varredura.abs().to_degrees() / 10.0).ceil().max(1.0) as usize);
    (0..=passos)
        .map(|i| {
            if i == 0 {
                a
            } else if i == passos {
                b
            } else {
                let t = ta + varredura * i as f64 / passos as f64;
                (centro.0 + r * t.cos(), centro.1 + r * t.sin())
            }
        })
        .collect()
}

/// Arredonda com um filete de raio `r` cada vértice interno de `v` (polígono aberto, pontas fixas).
fn arredondar_vertices(v: &[(f64, f64)], r: f64) -> Vec<(f64, f64)> {
    let n = v.len();
    let mut out = vec![v[0]];
    for i in 1..n - 1 {
        let p = v[i];
        let a = unitario((v[i - 1].0 - p.0, v[i - 1].1 - p.1));
        let b = unitario((v[i + 1].0 - p.0, v[i + 1].1 - p.1));
        let alfa = (a.0 * b.0 + a.1 * b.1).clamp(-1.0, 1.0).acos();
        let meia = alfa / 2.0;
        let t = r / meia.tan();
        let t1 = (p.0 + a.0 * t, p.1 + a.1 * t);
        let t2 = (p.0 + b.0 * t, p.1 + b.1 * t);
        let bis = unitario((a.0 + b.0, a.1 + b.1));
        let dc = r / meia.sin();
        let c = (p.0 + bis.0 * dc, p.1 + bis.1 * dc);
        let a1 = (t1.1 - c.1).atan2(t1.0 - c.0);
        let a2 = (t2.1 - c.1).atan2(t2.0 - c.0);
        let mut delta = a2 - a1;
        while delta > std::f64::consts::PI {
            delta -= std::f64::consts::TAU;
        }
        while delta < -std::f64::consts::PI {
            delta += std::f64::consts::TAU;
        }
        let passos = (delta.abs().to_degrees() / 5.0).ceil().max(1.0) as usize;
        out.push(t1);
        for k in 1..passos {
            let th = a1 + delta * k as f64 / passos as f64;
            out.push((c.0 + r * th.cos(), c.1 + r * th.sin()));
        }
        out.push(t2);
    }
    out.push(v[n - 1]);
    out
}

/// Repete o contorno `voltas` vezes (cada volta é uma passada completa do contorno).
fn repetir(contorno: &[(f64, f64)], voltas: usize) -> Vec<(f64, f64)> {
    (0..voltas).flat_map(|_| contorno.iter().copied()).collect()
}

/// Zigue-zague de `passadas` passadas sobre a parede, centrado em `centro` ao longo dela. Cada passada vai de um
/// lado do corpo ao outro, e a ponta passa da face por mais que o tremor: a altura da ponta (até o topo, já
/// arredondado) é `altura/2`, com altura = max(25 tolerâncias, 2 × espessura + 10 tolerâncias). O passo ao longo
/// é 6 tolerâncias. Sem filete, a ponta é um vértice. Com filete de raio `r` (em tolerâncias):
/// - se 2r < passo, o filete é o de um vértice de cunha (a ponta é fina, uns 10° na tolerância de 5 mm); o
///   vértice sobe o que o filete come, o que dá a altura da ponta arredondada no topo;
/// - se 2r = passo (raio de 3 tolerâncias), o filete é um semicírculo que liga duas pernas verticais ao passo de
///   distância: não há cunha, e a ponta é o topo do semicírculo.
///
/// `sigma` troca o lado do zigue-zague.
fn zigzag(centro: f64, sigma: f64, passadas: usize, raio_em_tol: f64, tol: f64) -> Vec<(f64, f64)> {
    let altura = (25.0 * tol).max(2.0 * ESPESSURA + 10.0 * tol);
    let meia = altura / 2.0;
    let passo = 6.0 * tol;
    let r = raio_em_tol * tol;
    let vertices = if r <= 0.0 {
        zigzag_vertices(centro, passadas, passo, meia)
    } else if 2.0 * r < passo - 1e-9 {
        // Vértice de cunha: o filete de raio `r` come `r / sen(a) − r` do vértice; ponto fixo, 60 passos (a
        // contração é 2r / passo, menor que 1).
        let mut sobe = 0.0;
        for _ in 0..60 {
            let a = (passo / (2.0 * (meia + sobe))).atan();
            sobe = r / a.sin() - r;
        }
        let v = zigzag_vertices_com_subida(centro, passadas, passo, meia, sobe);
        return arredondar_vertices(&v, r)
            .into_iter()
            .map(|(s, d)| (s, sigma * d))
            .collect();
    } else {
        zigzag_semicirculos(centro, passadas, r, meia)
    };
    vertices.into_iter().map(|(s, d)| (s, sigma * d)).collect()
}

/// Zigue-zague de vértices sem filete: `d` alterna +meia e −meia, com as pontas internas em ±meia.
fn zigzag_vertices(centro: f64, passadas: usize, passo: f64, meia: f64) -> Vec<(f64, f64)> {
    zigzag_vertices_com_subida(centro, passadas, passo, meia, 0.0)
}

/// Como [`zigzag_vertices`], com as pontas internas subidas `sobe` (o filete come o que o vértice sobe).
fn zigzag_vertices_com_subida(
    centro: f64,
    passadas: usize,
    passo: f64,
    meia: f64,
    sobe: f64,
) -> Vec<(f64, f64)> {
    let x0 = centro - passadas as f64 / 2.0 * passo;
    (0..=passadas)
        .map(|i| {
            let interno = i != 0 && i != passadas;
            let m = if interno { meia + sobe } else { meia };
            let d = if i % 2 == 0 { m } else { -m };
            (x0 + passo * i as f64, d)
        })
        .collect()
}

/// Zigue-zague de semicírculos (2r = passo): pernas verticais a 2r uma da outra, cada uma de `−l` a `+l`, com
/// `l = meia − r`, e as pontas são semicírculos de raio `r` por cima (ou por baixo), com o topo em `meia`.
fn zigzag_semicirculos(centro: f64, passadas: usize, r: f64, meia: f64) -> Vec<(f64, f64)> {
    let l = meia - r;
    let x0 = centro - (passadas as f64 - 1.0) * r;
    let mut v = Vec::new();
    for k in 0..passadas {
        let xk = x0 + k as f64 * 2.0 * r;
        let (ini, fim) = if k % 2 == 0 { (-l, l) } else { (l, -l) };
        v.push((xk, ini));
        v.push((xk, fim));
        if k + 1 < passadas {
            // Semicírculo de (xk, fim) a (xk + 2r, fim): por cima se `fim` é positivo, por baixo se não.
            let cx = xk + r;
            let (t0, t1) = if fim > 0.0 {
                (std::f64::consts::PI, 0.0)
            } else {
                (std::f64::consts::PI, std::f64::consts::TAU)
            };
            for i in 0..=36 {
                let t = t0 + (t1 - t0) * i as f64 / 36.0;
                v.push((cx + r * t.cos(), fim + r * t.sin()));
            }
        }
    }
    v
}

/// Zigue-zague com passo e altura irregulares: cada passo sai de 6 tolerâncias e cada altura de `altura`, cada um
/// variando até 50% (para mais e para menos), com a semente fixa. Cada passada vai de um lado do corpo ao outro.
fn zigzag_irregular(passadas: usize, tol: f64, semente: u64, sigma: f64) -> Vec<(f64, f64)> {
    let mut sorteio = Tremor::novo(semente, 0.5);
    let altura = (25.0 * tol).max(2.0 * ESPESSURA + 10.0 * tol);
    let meia = altura / 2.0;
    let mut s = 2000.0 - passadas as f64 / 2.0 * 6.0 * tol;
    let mut v = Vec::new();
    for i in 0..=passadas {
        let d = if i % 2 == 0 { meia } else { -meia };
        let fator_da_altura = 1.0 + sorteio.proximo();
        v.push((s, sigma * d * fator_da_altura));
        if i < passadas {
            s += 6.0 * tol * (1.0 + sorteio.proximo());
        }
    }
    v
}

/// O traço da forma, nas coordenadas (s, d) da parede: `s` ao longo do eixo, `d` na normal à esquerda.
/// `sigma` é o lado (+1 ou −1). `tol` é a tolerância do zoom (margem da janela e raio do rabisco).
fn trilha(forma: Forma, lado: LadoReferencia, sigma: f64, tol: f64) -> Vec<(f64, f64)> {
    let (lo, hi) = corpo(lado);
    match forma {
        Forma::Janela { largura } => {
            // A margem além das faces é pelo menos a tolerância: a caneta no zoom de 100 mm desenha a
            // janela mais larga que o tremor (a transversal tem de passar de 3 tolerâncias).
            let m = 60.0_f64.max(tol);
            amostrar(
                &[
                    (1000.0, lo - m),
                    (1000.0 + largura, lo - m),
                    (1000.0 + largura, hi + m),
                    (1000.0, hi + m),
                    (1000.0, lo - m),
                ],
                40.0,
            )
        }
        Forma::PortaArco { corda } => arco(1000.0 + corda / 2.0, 0.0, corda / 2.0, 180.0, 0.0, 5.0)
            .into_iter()
            .map(|(s, d)| (s, sigma * d))
            .collect(),
        Forma::ArcoAchatado { corda } => arco_entre(
            (1000.0, 0.0),
            (1000.0 + corda, 0.0),
            0.4 * corda,
            sigma > 0.0,
        ),
        Forma::PortaSimbolo {
            largura,
            desde_face,
        } => {
            let base = match (desde_face, sigma > 0.0) {
                (false, _) => 0.0,
                (true, true) => hi,
                (true, false) => lo,
            };
            let mut v = amostrar(&[(1000.0, base), (1000.0, base + sigma * largura)], 25.0);
            let quarto = arco(1000.0, 0.0, largura, 90.0, 0.0, 5.0);
            v.extend(
                quarto
                    .into_iter()
                    .skip(1)
                    .map(|(s, d)| (s, base + sigma * d)),
            );
            v
        }
        Forma::Rabisco {
            passadas,
            raio_em_tol,
        } => amostrar(
            &zigzag(2000.0, sigma, passadas, raio_em_tol, tol),
            tol.max(20.0),
        ),
        Forma::Nicho(w) => amostrar(
            &[
                (1000.0, 0.0),
                (1000.0, sigma * 600.0),
                (1000.0 + w, sigma * 600.0),
                (1000.0 + w, 0.0),
            ],
            40.0,
        ),
        Forma::NichoRedondo {
            largura,
            raio,
            fundo,
        } => {
            let v = [
                (1000.0, 0.0),
                (1000.0, sigma * fundo),
                (1000.0 + largura, sigma * fundo),
                (1000.0 + largura, 0.0),
            ];
            amostrar(&arredondar_vertices(&v, raio), 40.0)
        }
        Forma::Armario { voltas } => {
            let (d0, d1) = if sigma > 0.0 {
                (hi, hi + 600.0)
            } else {
                (lo - 600.0, lo)
            };
            let contorno = [
                (1000.0, d0),
                (1900.0, d0),
                (1900.0, d1),
                (1000.0, d1),
                (1000.0, d0),
            ];
            amostrar(&repetir(&contorno, voltas), 40.0)
        }
        Forma::Coluna => {
            let (d0, d1) = if sigma > 0.0 {
                (hi, hi + 300.0)
            } else {
                (lo - 300.0, lo)
            };
            amostrar(
                &[
                    (1000.0, d0),
                    (1300.0, d0),
                    (1300.0, d1),
                    (1000.0, d1),
                    (1000.0, d0),
                ],
                30.0,
            )
        }
        Forma::Pilar => amostrar(
            &[
                (1000.0, -200.0),
                (1400.0, -200.0),
                (1400.0, 200.0),
                (1000.0, 200.0),
                (1000.0, -200.0),
            ],
            40.0,
        ),
        Forma::Shaft => amostrar(
            &[
                (1000.0, 0.0),
                (1600.0, 0.0),
                (1600.0, sigma * 300.0),
                (1000.0, sigma * 300.0),
                (1000.0, 0.0),
            ],
            40.0,
        ),
        Forma::ComodoCentrado => amostrar(
            &[
                (1000.0, -350.0),
                (2500.0, -350.0),
                (2500.0, 350.0),
                (1000.0, 350.0),
                (1000.0, -350.0),
            ],
            50.0,
        ),
        Forma::CantoV => amostrar(
            &[(1000.0, 0.0), (1450.0, sigma * 450.0), (1900.0, 0.0)],
            40.0,
        ),
        Forma::SalaSobre => {
            let d_fora = sigma * 3000.0;
            amostrar(
                &[
                    (500.0, 0.0),
                    (3500.0, 0.0),
                    (3500.0, d_fora),
                    (500.0, d_fora),
                    (500.0, 0.0),
                ],
                60.0,
            )
        }
        Forma::IdaEVolta => amostrar(
            &[
                (1500.0, sigma * 400.0),
                (1500.0, -sigma * 400.0),
                (1500.0, sigma * 400.0),
            ],
            40.0,
        ),
        Forma::IdaEVoltaLonga => amostrar(
            &[
                (1000.0, -sigma * 30.0),
                (3000.0, -sigma * 30.0),
                (3000.0, sigma * 30.0),
                (1000.0, sigma * 30.0),
            ],
            40.0,
        ),
        Forma::ComodoAtravessa => amostrar(
            &[
                (1000.0, -700.0),
                (2500.0, -700.0),
                (2500.0, 700.0),
                (1000.0, 700.0),
                (1000.0, -700.0),
            ],
            50.0,
        ),
        Forma::DivisoriaRepassada => {
            let ida_e_volta = [(1000.0, 0.0), (1000.0, sigma * 1500.0), (1000.0, 0.0)];
            let mut v: Vec<(f64, f64)> = Vec::new();
            for _ in 0..5 {
                v.extend_from_slice(&ida_e_volta);
            }
            amostrar(&v, 40.0)
        }
        Forma::AoLongoDoCorpo => {
            let ida_e_volta = [(500.0, 0.0), (3500.0, 0.0), (500.0, 0.0)];
            let mut v: Vec<(f64, f64)> = Vec::new();
            for _ in 0..5 {
                v.extend_from_slice(&ida_e_volta);
            }
            amostrar(&v, 40.0)
        }
        Forma::SalaRepassada { voltas } => amostrar(
            &repetir(
                &[
                    (500.0, -1500.0),
                    (3500.0, -1500.0),
                    (3500.0, 1500.0),
                    (500.0, 1500.0),
                    (500.0, -1500.0),
                ],
                voltas,
            ),
            40.0,
        ),
        Forma::CorredorRepassado { voltas } => amostrar(
            &repetir(
                &[
                    (1000.0, -1500.0),
                    (2000.0, -1500.0),
                    (2000.0, 1500.0),
                    (1000.0, 1500.0),
                    (1000.0, -1500.0),
                ],
                voltas,
            ),
            40.0,
        ),
        Forma::QuartoSemFolha { largura } => arco(1000.0 + largura, 0.0, largura, 180.0, 90.0, 5.0)
            .into_iter()
            .map(|(s, d)| (s, sigma * d))
            .collect(),
        Forma::CruzamentoReforcado { voltas } => {
            let vertices: Vec<(f64, f64)> = (0..=voltas)
                .map(|i| {
                    if i % 2 == 0 {
                        (960.0, sigma * -1500.0)
                    } else {
                        (1040.0, sigma * 1500.0)
                    }
                })
                .collect();
            amostrar(&vertices, 40.0)
        }
        Forma::SalaAlternada { voltas } => {
            let ida = [
                (500.0, -1500.0),
                (3500.0, -1500.0),
                (3500.0, 1500.0),
                (500.0, 1500.0),
                (500.0, -1500.0),
            ];
            let volta = [
                (500.0, -1500.0),
                (500.0, 1500.0),
                (3500.0, 1500.0),
                (3500.0, -1500.0),
                (500.0, -1500.0),
            ];
            let mut v: Vec<(f64, f64)> = Vec::new();
            for k in 0..voltas {
                let laco = if k % 2 == 0 { &ida } else { &volta };
                v.extend_from_slice(laco);
            }
            amostrar(&v, 40.0)
        }
        Forma::RabiscoIrregular { passadas, semente } => amostrar(
            &zigzag_irregular(
                passadas,
                tol,
                0xC0FFEE + passadas as u64 + 1000 * semente,
                sigma,
            ),
            tol.max(20.0),
        ),
        Forma::TrianguloRepassado => {
            let a = (1000.0, lo - 60.0);
            let b = (2200.0, lo - 60.0);
            let c = (1600.0, hi + 60.0);
            let mut v = Vec::new();
            for _ in 0..2 {
                v.extend_from_slice(&[a, b, c, a]);
            }
            amostrar(&v, 40.0)
        }
    }
}

/// O traço da forma já na planta, no sentido pedido. Com `com_tremor` (a semente), tremor até a tolerância.
fn traco_na_planta(
    forma: Forma,
    q: &Quadro,
    lado: LadoReferencia,
    sigma: f64,
    traco_invertido: bool,
    tol: f64,
    com_tremor: Option<u64>,
) -> Vec<PontoPlanta> {
    let mut pontos = na_planta(q, &trilha(forma, lado, sigma, tol));
    if let Some(semente) = com_tremor {
        pontos = com_tremor_do_zoom(&pontos, semente, tol);
    }
    if traco_invertido {
        pontos = invertido(&pontos);
    }
    pontos
}

fn com_tremor_do_zoom(pontos: &[PontoPlanta], semente: u64, tol: f64) -> Vec<PontoPlanta> {
    com_tremor(pontos, semente, tol)
}

/// O que a forma deveria dar, conferido em duas partes. `tipo`: o gesto certo, na parede certa, com a
/// folha do lado certo e a dobradiça na ponta certa (para a porta). `medida`: além disso, a largura e a
/// posição dentro da precisão do traço (com tremor, a largura vale a até 50 mm, um passo de arredondamento,
/// e a posição a até 100 mm; sem tremor, a largura exata e a posição a 2 mm). `outro`: trocou um gesto por
/// outro (porta por janela, janela por apagar, e assim por diante). Tem de ser sempre falso.
/// `gesto_esperado` é a faixa do caso: se o desenho é pequeno demais para ser gesto, ou não passa de 4 passadas,
/// o certo é `Parede`.
#[derive(Default, Clone, Copy, Debug)]
struct Acerto {
    tipo: bool,
    medida: bool,
    outro: bool,
}

/// O tipo de um gesto lido: "porta", "janela" ou "apagar" (`None` para parede).
fn tipo_do_gesto(g: Gesto) -> Option<&'static str> {
    match g {
        Gesto::Porta { .. } => Some("porta"),
        Gesto::Janela { .. } => Some("janela"),
        Gesto::Apagar { .. } => Some("apagar"),
        Gesto::Parede => None,
    }
}

/// As condições de um traço: o lado (sigma), o sentido do traço, se tem tremor e se o caso é gesto.
#[derive(Clone, Copy, Debug)]
struct Caso {
    sigma: f64,
    traco_invertido: bool,
    com_tremor: bool,
    gesto_esperado: bool,
}

fn acertou(forma: Forma, g: Gesto, id: Id<Parede>, q: &Quadro, caso: Caso) -> Acerto {
    let Caso {
        sigma,
        traco_invertido,
        com_tremor,
        gesto_esperado,
    } = caso;
    let outro = match (forma.tipo_esperado(), tipo_do_gesto(g)) {
        (Some(esperado), Some(lido)) => esperado != lido,
        _ => false,
    };
    if !gesto_esperado {
        // Quem não é gesto é parede, sem exceção: nem apagar. Uma parede que some por um rabisco de 4 passadas
        // ou por uma sala repassada é o erro que este teste existe para pegar.
        let ok = matches!(g, Gesto::Parede);
        return Acerto {
            tipo: ok,
            medida: ok,
            outro: false,
        };
    }
    let (tol_larg, tol_pos) = if com_tremor {
        (50.0, 100.0)
    } else {
        (0.5, 2.0)
    };
    if let Some((largura_esp, dob_esp)) = forma.porta_esperada(traco_invertido) {
        let (tipo, medida) = match g {
            Gesto::Porta {
                parede,
                centro,
                largura,
                dobradica,
                lado,
                ..
            } => {
                let (sc, _) = q.local(centro);
                let (sd, _) = q.local(dobradica);
                let (_, dl) = q.local(lado);
                let tipo = parede == id && dl * sigma > 0.0 && (sd - dob_esp).abs() < 450.0;
                let medida = tipo
                    && (largura - largura_esp).abs() <= tol_larg
                    && (sc - (1000.0 + largura_esp / 2.0)).abs() <= tol_pos
                    && (sd - dob_esp).abs() <= tol_pos;
                (tipo, medida)
            }
            _ => (false, false),
        };
        return Acerto {
            tipo,
            medida,
            outro,
        };
    }
    let (tipo, medida) = match (forma, g) {
        (
            Forma::Janela { largura },
            Gesto::Janela {
                parede,
                centro,
                largura: lida,
            },
        ) => {
            let tipo = parede == id;
            let medida = tipo
                && (lida - largura).abs() <= tol_larg
                && (q.local(centro).0 - (1000.0 + largura / 2.0)).abs() <= tol_pos;
            (tipo, medida)
        }
        (Forma::Rabisco { .. } | Forma::RabiscoIrregular { .. }, Gesto::Apagar { item }) => {
            let ok = item == Item::Parede(id);
            (ok, ok)
        }
        _ => (false, false),
    };
    Acerto {
        tipo,
        medida,
        outro,
    }
}

/// Contagens de um caso (forma × tamanho × par): sem tremor, em todas as combinações (ângulo, lado de
/// referência, sentido da parede, sentido do traço, lado do traço); com tremor, 50 sementes por combinação.
#[derive(Default, Clone, Copy, Debug)]
struct Taxas {
    n_sem: usize,
    tipo_sem: usize,
    medida_sem: usize,
    outro_sem: usize,
    n_com: usize,
    tipo_com: usize,
    medida_com: usize,
    outro_com: usize,
}

fn taxa_por_caso(forma: Forma, tol: f64, enc: f64) -> Taxas {
    let gesto_esperado = forma.faixa(tol) != Faixa::Parede;
    let sementes = if forma.tem_meta(tol) {
        SEMENTES
    } else {
        SEMENTES_SEM_META
    };
    let mut t = Taxas::default();
    for &graus in &ANGULOS {
        for &lado in &LADOS {
            for parede_invertida in [false, true] {
                let (c, id, q) = cenario(graus, lado, parede_invertida);
                for sigma in [1.0, -1.0] {
                    for traco_invertido in [false, true] {
                        // Sem tremor.
                        let pontos =
                            traco_na_planta(forma, &q, lado, sigma, traco_invertido, tol, None);
                        let g = reconhecer(&c.projeto, c.nivel, &pontos, tol, enc);
                        let caso = Caso {
                            sigma,
                            traco_invertido,
                            com_tremor: false,
                            gesto_esperado,
                        };
                        let a = acertou(forma, g, id, &q, caso);
                        t.n_sem += 1;
                        t.tipo_sem += usize::from(a.tipo);
                        t.medida_sem += usize::from(a.medida);
                        t.outro_sem += usize::from(a.outro);
                        // Com tremor de até a tolerância, sementes fixas.
                        for semente in 1..=sementes {
                            let pontos = traco_na_planta(
                                forma,
                                &q,
                                lado,
                                sigma,
                                traco_invertido,
                                tol,
                                Some(semente * 7919 + graus as u64),
                            );
                            let g = reconhecer(&c.projeto, c.nivel, &pontos, tol, enc);
                            let caso = Caso {
                                sigma,
                                traco_invertido,
                                com_tremor: true,
                                gesto_esperado,
                            };
                            let a = acertou(forma, g, id, &q, caso);
                            t.n_com += 1;
                            t.tipo_com += usize::from(a.tipo);
                            t.medida_com += usize::from(a.medida);
                            t.outro_com += usize::from(a.outro);
                        }
                    }
                }
            }
        }
    }
    t
}

/// Os casos rodam em paralelo (um fio por núcleo, até o fim da lista). O resultado sai na ordem da lista.
fn taxas_em_paralelo(casos: &[(Forma, f64, f64)]) -> Vec<Taxas> {
    let proximo = AtomicUsize::new(0);
    let resultados: Mutex<Vec<Option<Taxas>>> = Mutex::new(vec![None; casos.len()]);
    let fios = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .clamp(1, casos.len().max(1));
    std::thread::scope(|escopo| {
        for _ in 0..fios {
            escopo.spawn(|| {
                loop {
                    let i = proximo.fetch_add(1, Ordering::Relaxed);
                    if i >= casos.len() {
                        break;
                    }
                    let (forma, tol, enc) = casos[i];
                    let t = taxa_por_caso(forma, tol, enc);
                    resultados.lock().expect("resultados")[i] = Some(t);
                }
            });
        }
    });
    resultados
        .into_inner()
        .expect("resultados")
        .into_iter()
        .map(|t| t.expect("caso calculado"))
        .collect()
}

/// Meta com tremor de cada faixa (sem tremor, a meta é 100% em todas as faixas com meta). `None`: sem meta.
fn meta_com_tremor(faixa: Faixa) -> Option<f64> {
    match faixa {
        Faixa::Parede | Faixa::Alta => Some(0.98),
        Faixa::ArcoAchatado => Some(0.85),
        Faixa::SemMeta => None,
    }
}

/// Confere cada caso (forma, tolerância, encaixe). Imprime a tabela inteira (todos os tamanhos e pares, inclusive
/// os sem meta) e só então falha, com a lista de todos os casos fora da meta. "Trocar gesto por outro" é falha
/// em todo caso, com ou sem meta.
fn conferir_casos_em(casos: &[(Forma, f64, f64)]) {
    let taxas = taxas_em_paralelo(casos);
    let mut falhas: Vec<String> = Vec::new();
    for (&(forma, tol, enc), t) in casos.iter().zip(&taxas) {
        let faixa = forma.faixa(tol);
        let meta = if forma.tem_meta(tol) {
            meta_com_tremor(faixa)
        } else {
            None
        };
        let razao = forma
            .tamanho()
            .map_or("-".to_owned(), |v| format!("{:.1}", v / tol));
        let pct_tipo = 100.0 * t.tipo_com as f64 / t.n_com as f64;
        let pct_medida = 100.0 * t.medida_com as f64 / t.n_com as f64;
        let texto_meta = meta.map_or("sem meta".to_owned(), |m| format!("meta {:.0}%", m * 100.0));
        println!(
            "{:<72} tam/tol {:>5} faixa {:<12} {:<9} tol {:>3.0} enc {:>5.1} | sem tremor: tipo {}/{}, medida {}/{}, outro {} | com tremor: tipo {}/{} = {:.1}%, medida {}/{} = {:.1}%, outro {} ({} sementes)",
            forma.nome(),
            razao,
            format!("{faixa:?}"),
            texto_meta,
            tol,
            enc,
            t.tipo_sem,
            t.n_sem,
            t.medida_sem,
            t.n_sem,
            t.outro_sem,
            t.tipo_com,
            t.n_com,
            pct_tipo,
            t.medida_com,
            t.n_com,
            pct_medida,
            t.outro_com,
            t.n_com / 96
        );
        if t.outro_sem + t.outro_com > 0 {
            falhas.push(format!(
                "{} tol {tol}: trocou gesto por outro ({} sem tremor, {} com tremor); tem de ser 0",
                forma.nome(),
                t.outro_sem,
                t.outro_com
            ));
        }
        let Some(meta) = meta else { continue };
        if t.tipo_sem != t.n_sem {
            falhas.push(format!(
                "{} tol {tol}: sem tremor, o tipo tem de acertar tudo ({}/{})",
                forma.nome(),
                t.tipo_sem,
                t.n_sem
            ));
        }
        if t.medida_sem != t.n_sem {
            falhas.push(format!(
                "{} tol {tol}: sem tremor, a medida tem de acertar tudo ({}/{})",
                forma.nome(),
                t.medida_sem,
                t.n_sem
            ));
        }
        if (t.tipo_com as f64) < meta * t.n_com as f64 {
            falhas.push(format!(
                "{} tol {tol} ({faixa:?}): tipo com tremor {pct_tipo:.1}%, meta {:.0}%",
                forma.nome(),
                meta * 100.0
            ));
        }
        // A medida com tremor só é exigida até 20 mm: a 60 mm de tremor a largura varia um passo.
        if tol <= 20.0 && (t.medida_com as f64) < meta * t.n_com as f64 {
            falhas.push(format!(
                "{} tol {tol} ({faixa:?}): medida com tremor {pct_medida:.1}%, meta {:.0}%",
                forma.nome(),
                meta * 100.0
            ));
        }
    }
    assert!(
        falhas.is_empty(),
        "{} caso(s) fora da meta:\n{}",
        falhas.len(),
        falhas.join("\n")
    );
}

fn conferir_casos_nos_pares(formas: &[Forma], pares: &[(f64, f64)]) {
    let casos: Vec<(Forma, f64, f64)> = formas
        .iter()
        .flat_map(|&f| pares.iter().map(move |&(tol, enc)| (f, tol, enc)))
        .collect();
    conferir_casos_em(&casos);
}

fn conferir_casos(formas: &[Forma]) {
    conferir_casos_nos_pares(formas, &PARES);
}

#[test]
fn janela_retangulo_sobre_a_parede() {
    conferir_casos(&[
        Forma::Janela { largura: 600.0 },
        Forma::Janela { largura: 900.0 },
        Forma::Janela { largura: 1200.0 },
        Forma::Janela { largura: 1500.0 },
        Forma::Janela { largura: 2000.0 },
    ]);
}

#[test]
fn porta_de_arco_com_as_pontas_na_parede() {
    conferir_casos(&[
        Forma::PortaArco { corda: 600.0 },
        Forma::PortaArco { corda: 900.0 },
        Forma::PortaArco { corda: 1200.0 },
    ]);
}

#[test]
fn arco_achatado_com_as_pontas_na_parede_segue_porta() {
    conferir_casos(&[
        Forma::ArcoAchatado { corda: 600.0 },
        Forma::ArcoAchatado { corda: 900.0 },
        Forma::ArcoAchatado { corda: 1200.0 },
        Forma::ArcoAchatado { corda: 1500.0 },
    ]);
}

#[test]
fn porta_com_simbolo_do_projetista() {
    conferir_casos(&[
        Forma::PortaSimbolo {
            largura: 900.0,
            desde_face: false,
        },
        Forma::PortaSimbolo {
            largura: 600.0,
            desde_face: false,
        },
        Forma::PortaSimbolo {
            largura: 1000.0,
            desde_face: false,
        },
        Forma::PortaSimbolo {
            largura: 800.0,
            desde_face: false,
        },
        Forma::PortaSimbolo {
            largura: 1200.0,
            desde_face: false,
        },
    ]);
}

/// Item 3: o símbolo desenhado desde a face da parede (não do eixo) é porta, com a folha de 600 a 1000 mm.
#[test]
fn simbolo_do_projetista_desde_a_face_e_porta() {
    conferir_casos(&[
        Forma::PortaSimbolo {
            largura: 600.0,
            desde_face: true,
        },
        Forma::PortaSimbolo {
            largura: 800.0,
            desde_face: true,
        },
        Forma::PortaSimbolo {
            largura: 1000.0,
            desde_face: true,
        },
        Forma::PortaSimbolo {
            largura: 1200.0,
            desde_face: true,
        },
    ]);
}

#[test]
fn rabisco_apaga_a_parede_cruzada() {
    conferir_casos(&[
        Forma::Rabisco {
            passadas: 5,
            raio_em_tol: 0.0,
        },
        Forma::Rabisco {
            passadas: 7,
            raio_em_tol: 0.0,
        },
        Forma::Rabisco {
            passadas: 12,
            raio_em_tol: 0.0,
        },
    ]);
}

/// Item 2: pontas redondas (raio de 1 a 3 tolerâncias) são um rabisco, com 5, 7 e 12 passadas.
#[test]
fn rabisco_de_pontas_redondas_apaga_a_parede() {
    let mut formas = Vec::new();
    for passadas in [5, 7, 12] {
        for raio_em_tol in [1.0, 2.0, 3.0] {
            formas.push(Forma::Rabisco {
                passadas,
                raio_em_tol,
            });
        }
    }
    conferir_casos(&formas);
}

/// Não apagam: 4 passadas (o contrato as mantém como parede), com pontas vivas e com filete de 1 a 3 tolerâncias.
#[test]
fn quatro_passadas_nao_apagam_a_parede() {
    let formas = [0.0, 1.0, 2.0, 3.0].map(|raio_em_tol| Forma::Rabisco {
        passadas: 4,
        raio_em_tol,
    });
    conferir_casos(&formas);
}

/// Não apagam: a sala desenhada por cima da parede e repassada 2 e 3 vezes (cada volta atravessa a parede duas
/// vezes, então 4 a 6 travessias, mas o giro soma 360° por volta), o corredor estreito de 1000 × 3000 repassado
/// e o armário encostado repassado. Nenhum deles é rabisco.
#[test]
fn voltas_por_cima_da_parede_nao_apagam() {
    conferir_casos(&[
        Forma::SalaRepassada { voltas: 2 },
        Forma::SalaRepassada { voltas: 3 },
        Forma::CorredorRepassado { voltas: 3 },
        Forma::Armario { voltas: 3 },
    ]);
}

/// Não é gesto: quarto de círculo sem a folha. Começa na parede e termina à distância da largura, sem voltar
/// à parede, então não é porta (a ponta não volta à parede): parede, em todos os pares e combinações.
#[test]
fn quarto_de_circulo_sem_a_folha_e_parede() {
    conferir_casos(&[
        Forma::QuartoSemFolha { largura: 600.0 },
        Forma::QuartoSemFolha { largura: 900.0 },
        Forma::QuartoSemFolha { largura: 1200.0 },
    ]);
}

/// C1: quem reforça a mesma linha atravessa sempre no mesmo lugar (ao longo ≈ 1000): não é rabisco, em todos os
/// pares, com e sem tremor. O rabisco de verdade vai andando (ver `rabisco_apaga_a_parede_cruzada`).
#[test]
fn reforco_da_mesma_linha_nao_apaga_a_parede() {
    conferir_casos(&[
        Forma::CruzamentoReforcado { voltas: 5 },
        Forma::CruzamentoReforcado { voltas: 7 },
    ]);
}

/// C1: quem repassa uma sala com a 2ª volta ao contrário atravessa a parede só nas duas pontas da sala (ao longo 500
/// e 3500), e o giro soma 360°. Não é rabisco, em todos os pares, com e sem tremor.
#[test]
fn sala_repassada_ao_contrario_nao_apaga_a_parede() {
    conferir_casos(&[Forma::SalaAlternada { voltas: 3 }]);
}

/// S4: rabiscos com passo e altura irregulares (até 50%). São 10 desenhos por contagem de passadas, cada um com
/// semente própria. Só a tabela (`cargo test -p croqui --test gestos -- --nocapture`): sem meta; o que tem de dar
/// zero é trocar o gesto por outro.
#[test]
fn rabisco_irregular_so_aparece_na_tabela() {
    let mut casos: Vec<(Forma, f64, f64)> = Vec::new();
    for passadas in [5, 7, 12] {
        for semente in 1..=10u64 {
            for &(tol, enc) in &PARES {
                casos.push((Forma::RabiscoIrregular { passadas, semente }, tol, enc));
            }
        }
    }
    conferir_casos_em(&casos);
}

/// S2: o lado da folha é o da corda, não o do eixo. Parede de 250 (corpo de −250 a 0), tolerância 60 e encaixe 270:
/// arco de corda 800 e altura 245 desde a face externa (d = −250). O ápice fica em d = −5: do lado de d positivo da
/// corda, mas do lado de d negativo do eixo. A folha abre para d positivo, para o lado do arco.
#[test]
fn arco_desde_a_face_externa_abre_para_o_lado_da_corda() {
    let mut c = cena();
    let (amb, nivel) = (c.amb, c.nivel);
    let id_parede = c
        .projeto
        .transacao("parede", |tx| {
            Ok(tx.inserir(Parede {
                ambiente: amb,
                nivel: Some(nivel),
                inicio: pt(0.0, 0.0),
                fim: pt(4000.0, 0.0),
                espessura: 250.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Esquerdo,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            }))
        })
        .expect("parede")
        .0;
    let q = Quadro::da_parede(pt(0.0, 0.0), pt(4000.0, 0.0));
    let locais = arco_entre((1000.0, -250.0), (1800.0, -250.0), 245.0, true);
    let pontos = na_planta(&q, &locais);
    let g = reconhecer(&c.projeto, c.nivel, &pontos, 60.0, 270.0);
    let Gesto::Porta {
        parede, largura, ..
    } = g
    else {
        panic!("arco desde a face externa não virou porta: {g:?}");
    };
    assert_eq!(parede, id_parede);
    assert!((largura - 800.0).abs() < 1e-9, "largura {largura}");
    let (id, _, _) = inserir(&mut c.projeto, c.nivel, &g, Fase::Existente).expect("porta");
    let sentido = c
        .projeto
        .aberturas()
        .obter(id)
        .and_then(|a| a.sentido)
        .expect("a porta tem sentido");
    // Com a referência Esquerdo, o lado de d positivo é o da referência: a folha abre para ele.
    assert!(
        sentido.abre_para_referencia,
        "a folha tem de abrir para d positivo (o lado do arco), e abriu para o outro"
    );
}

#[test]
fn nao_podem_ser_gesto_so_parede() {
    let formas = [
        Forma::Nicho(600.0),
        Forma::Nicho(900.0),
        Forma::Nicho(1200.0),
        Forma::Armario { voltas: 1 },
        Forma::CantoV,
        Forma::SalaSobre,
        Forma::IdaEVolta,
        Forma::Coluna,
        Forma::ComodoAtravessa,
        Forma::IdaEVoltaLonga,
        Forma::DivisoriaRepassada,
        Forma::AoLongoDoCorpo,
        Forma::Pilar,
        Forma::Shaft,
        Forma::TrianguloRepassado,
    ];
    for forma in formas {
        assert!(!forma.e_gesto(), "{}", forma.nome());
    }
    conferir_casos(&formas);
}

/// Os nichos em U (600, 900 e 1200 mm) em todas as combinações de ângulo, lado e sentido, com tremor.
#[test]
fn nicho_em_u_de_600_900_e_1200_e_parede() {
    conferir_casos(&[
        Forma::Nicho(600.0),
        Forma::Nicho(900.0),
        Forma::Nicho(1200.0),
    ]);
}

/// Item 2 (B2): nicho, shaft ou lavabo de cantos redondos não é porta. Larguras 500 a 1500 mm, raios de
/// 10, 20 e 30% da largura, fundos de 0,4, 0,7 e 1,0 da largura; só nos pares em que o raio passa da
/// tolerância.
#[test]
fn nicho_de_cantos_redondos_e_parede() {
    let mut casos: Vec<(Forma, f64, f64)> = Vec::new();
    for largura in [500.0, 900.0, 1200.0, 1500.0] {
        for frac_raio in [0.10, 0.20, 0.30] {
            for frac_fundo in [0.4, 0.7, 1.0] {
                let raio = frac_raio * largura;
                for &(tol, enc) in &PARES {
                    if raio > tol {
                        let forma = Forma::NichoRedondo {
                            largura,
                            raio,
                            fundo: frac_fundo * largura,
                        };
                        casos.push((forma, tol, enc));
                    }
                }
            }
        }
    }
    conferir_casos_em(&casos);
}

/// Item 5: pilar 400 × 400 e shaft 600 × 300 desde o eixo são parede (a janela tem de ser ao longo ≥ 1,2 ×
/// transversal, com o centro no meio do corpo e folga de até 200 mm). O cômodo 1500 × 700 centrado saiu daqui:
/// ver `comodo_centrado_de_perto_e_parede_e_de_longe_e_janela`.
#[test]
fn pilar_e_shaft_sao_parede() {
    conferir_casos(&[Forma::Pilar, Forma::Shaft]);
}

/// Cômodo 1500 × 700 centrado na parede (Felipe, 29/12/2026). Com a tolerância de perto (5 e 20 mm) é parede. Com
/// a tolerância de longe (40, 60 e 100 mm, o zoom afastado), o desenho fica com a altura da janela e se confunde
/// com o retângulo que o projetista desenhou: é janela, sem tremor, em 0 e 45 graus e nos três lados de referência.
#[test]
fn comodo_centrado_de_perto_e_parede_e_de_longe_e_janela() {
    conferir_casos_nos_pares(&[Forma::ComodoCentrado], &[(5.0, 22.5), (20.0, 90.0)]);
    for graus in [0.0, 45.0] {
        for lado in LADOS {
            for (tol, enc) in [(40.0, 180.0), (60.0, 270.0), (100.0, 300.0)] {
                let (c, id, q) = cenario(graus, lado, false);
                let pontos =
                    traco_na_planta(Forma::ComodoCentrado, &q, lado, 1.0, false, tol, None);
                match reconhecer(&c.projeto, c.nivel, &pontos, tol, enc) {
                    Gesto::Janela {
                        parede, largura, ..
                    } => {
                        assert!(parede == id, "{graus} graus, {lado:?}, tolerância {tol}");
                        assert_eq!(largura, 1500.0, "{graus} graus, {lado:?}, tolerância {tol}");
                    }
                    outro => panic!("{graus} graus, {lado:?}, tolerância {tol}: {outro:?}"),
                }
            }
        }
    }
}

/// Janela pelo dedo no iPhone (Felipe, 29/12/2026): 0,0704 px/mm, tolerância 56,8 mm, encaixe 255,7 mm, parede de
/// 150 mm (a espessura do cenário). Retângulo de 1374 mm ao longo, com a transversal de 26, 38, 50, 64 e 70 px e o
/// centro desviado do meio do corpo em -0,12, 0 e +0,12 da transversal: é janela de 1350 mm (1374 arredonda a 1350).
/// Com desvio de 0,3 da transversal, nas transversais de 50 e 70 px, é parede.
#[test]
fn janela_do_dedo_no_iphone() {
    const PX_POR_MM: f64 = 0.0704;
    const TOLERANCIA: f64 = 56.8;
    const ENCAIXE: f64 = 255.7;
    const AO_LONGO: f64 = 1374.0;
    // Retângulo sobre a parede: `desvio` em fração da transversal, a partir do meio do corpo.
    let retangulo = |q: &Quadro, lado: LadoReferencia, transversal: f64, desvio: f64| {
        let (lo, hi) = corpo(lado);
        let centro = (lo + hi) / 2.0 + desvio * transversal;
        let (d0, d1) = (centro - transversal / 2.0, centro + transversal / 2.0);
        let (s0, s1) = (1000.0, 1000.0 + AO_LONGO);
        na_planta(
            q,
            &amostrar(&[(s0, d0), (s1, d0), (s1, d1), (s0, d1), (s0, d0)], 40.0),
        )
    };
    for lado in LADOS {
        for px in [26.0, 38.0, 50.0, 64.0, 70.0] {
            let transversal = px / PX_POR_MM;
            for desvio in [-0.12, 0.0, 0.12] {
                let (c, id, q) = cenario(0.0, lado, false);
                let pontos = retangulo(&q, lado, transversal, desvio);
                match reconhecer(&c.projeto, c.nivel, &pontos, TOLERANCIA, ENCAIXE) {
                    Gesto::Janela {
                        parede, largura, ..
                    } => {
                        assert!(parede == id, "{px} px, desvio {desvio}, {lado:?}");
                        assert_eq!(largura, 1350.0, "{px} px, desvio {desvio}, {lado:?}");
                    }
                    outro => panic!("{px} px, desvio {desvio}, {lado:?}: {outro:?}"),
                }
            }
        }
    }
    for lado in LADOS {
        for px in [50.0, 70.0] {
            let transversal = px / PX_POR_MM;
            for desvio in [-0.3, 0.3] {
                let (c, _, q) = cenario(0.0, lado, false);
                let pontos = retangulo(&q, lado, transversal, desvio);
                assert_eq!(
                    reconhecer(&c.projeto, c.nivel, &pontos, TOLERANCIA, ENCAIXE),
                    Gesto::Parede,
                    "{px} px, desvio {desvio}, {lado:?}"
                );
            }
        }
    }
}

/// Item 1: encostar não é cruzar. A divisória nascida na parede, repassada 5 vezes, não a apaga.
#[test]
fn divisoria_repassada_nao_apaga_a_parede_onde_nasce() {
    conferir_casos(&[Forma::DivisoriaRepassada]);
}

/// Item 1: passadas ao longo do corpo (dentro da parede) não contam como cruzamento.
#[test]
fn passadas_ao_longo_do_corpo_nao_apagam() {
    conferir_casos(&[Forma::AoLongoDoCorpo]);
}

/// B1: a ida e a volta sobre a parede (uma em −30, outra em +30) não viram janela, em todos os pares.
#[test]
fn ida_e_volta_ao_longo_da_parede_vira_parede_em_todos_os_pares() {
    conferir_casos(&[Forma::IdaEVoltaLonga]);
}

/// S2: um triângulo (meio retângulo, preenchimento 0,5) repassado não pode virar janela pela área somada.
#[test]
fn triangulo_repassado_nao_vira_janela() {
    conferir_casos(&[Forma::TrianguloRepassado]);
}

/// Item 4: a largura é |sb − sa| ao longo da parede, não a corda. A corda oblíqua tem o vão ao longo da parede e
/// a normal até o encaixe (as duas pontas têm de estar junto da parede). A altura do arco é metade da corda. O
/// vão é escolhido por par: tem de estar na faixa de gesto (R1, medida crua), e a corda tem de passar
/// do arredondamento de 50 mm, senão o teste não distingue largura de corda. Com encaixe de 22,5 e 90 mm a normal
/// cabe mas a corda não se distingue da largura, por isso esses pares não entram.
#[test]
fn corda_oblíqua_dá_largura_ao_longo_da_parede() {
    // (tolerância, encaixe, vão ao longo, normal). A normal é igual ao encaixe.
    let pares: [(f64, f64, f64, f64); 3] = [
        (40.0, 180.0, 800.0, 180.0),
        (60.0, 270.0, 1000.0, 270.0),
        (100.0, 300.0, 1500.0, 300.0),
    ];
    for (tol, enc, vao, normal) in pares {
        let (c, id, q) = cenario(0.0, LadoReferencia::Centro, false);
        let corda = vao.hypot(normal);
        let altura = corda / 2.0;
        let locais = arco_entre((1000.0, 0.0), (1000.0 + vao, normal), altura, true);
        let pontos = na_planta(&q, &locais);
        let g = reconhecer(&c.projeto, c.nivel, &pontos, tol, enc);
        let Gesto::Porta {
            parede,
            largura,
            dobradica,
            lado,
            ..
        } = g
        else {
            panic!("tol {tol}: corda oblíqua de {vao} não virou porta: {g:?}");
        };
        assert_eq!(parede, id, "tol {tol}");
        assert!(
            (largura - vao).abs() < 1e-9,
            "tol {tol}: largura {largura}, esperada {vao} (a corda seria {corda:.0})"
        );
        let (sd, _) = q.local(dobradica);
        assert!((sd - 1000.0).abs() < 1.0, "tol {tol}: dobradiça em {sd}");
        let (_, dl) = q.local(lado);
        assert!(
            dl > 0.0,
            "tol {tol}: o lado do arco fica do lado de d > 0: {dl}"
        );
    }
}

/// Item 4: arco da face −150 até +120 (parede de −150 a 0, encaixe 180) abre para o lado certo. O lado é o
/// ponto do arco mais longe da corda, com o sinal dela, e não o mais longe do eixo (que pegaria as pontas,
/// na face).
#[test]
fn arco_da_face_ate_o_outro_lado_abre_para_o_lado_certo() {
    let mut c = cena();
    let id = parede(
        &mut c,
        pt(0.0, 0.0),
        pt(4000.0, 0.0),
        LadoReferencia::Esquerdo,
    );
    let q = Quadro::da_parede(pt(0.0, 0.0), pt(4000.0, 0.0));
    let locais = arco_entre((1000.0, -150.0), (1900.0, -150.0), 270.0, true);
    let pontos = na_planta(&q, &locais);
    let g = reconhecer(&c.projeto, c.nivel, &pontos, 40.0, 180.0);
    let Gesto::Porta {
        parede,
        largura,
        lado,
        ..
    } = g
    else {
        panic!("arco da face não virou porta: {g:?}");
    };
    assert_eq!(parede, id);
    assert!((largura - 900.0).abs() < 1e-9, "largura {largura}");
    let (_, dl) = q.local(lado);
    assert!(
        (dl - 120.0).abs() < 1.0,
        "o lado tem de ser o ápice do arco (+120), deu {dl}"
    );
}

#[test]
fn regressao_tracos_de_parede_do_croqui_seguem_parede() {
    // Os traços de parede que `tests/croqui.rs` desenha: retângulo fechado (4 x 3 m), sala em L, U preso a
    // uma parede e cômodo colado, com tremor de semente fixa (20 sementes por forma).
    let retangulo = |x: f64, y: f64, w: f64, h: f64| {
        let mut v = Vec::new();
        for i in 0..=20 {
            v.push(pt(x + w * i as f64 / 20.0, y));
        }
        for i in 1..=15 {
            v.push(pt(x + w, y + h * i as f64 / 15.0));
        }
        for i in 1..=20 {
            v.push(pt(x + w - w * i as f64 / 20.0, y + h));
        }
        for i in 1..=15 {
            v.push(pt(x, y + h - h * i as f64 / 15.0));
        }
        v
    };
    let u = vec![
        pt(0.0, 0.0),
        pt(0.0, 1000.0),
        pt(900.0, 1000.0),
        pt(900.0, 0.0),
    ];
    let l = vec![
        pt(0.0, 0.0),
        pt(6000.0, 0.0),
        pt(6000.0, 3000.0),
        pt(3000.0, 3000.0),
        pt(3000.0, 6000.0),
        pt(0.0, 6000.0),
        pt(0.0, 0.0),
    ];
    let casos: Vec<(&str, Vec<PontoPlanta>)> = vec![
        ("retângulo 4 x 3 m", retangulo(0.0, 0.0, 4000.0, 3000.0)),
        ("L de seis lados", l),
        ("U de 900 x 1000 sem parede", u),
    ];
    let c = cena();
    for (nome, pontos) in casos {
        for semente in 0..20u64 {
            let pts = if semente == 0 {
                pontos.clone()
            } else {
                com_tremor(&pontos, semente, 4.0)
            };
            let g = reconhecer(&c.projeto, c.nivel, &pts, 5.0, 22.5);
            assert_eq!(g, Gesto::Parede, "{nome}, semente {semente}");
        }
    }
    // Parede que já existe e um traço de parede em cima dela, como a planta do croqui desenha.
    let mut c2 = cena();
    let _ = parede(
        &mut c2,
        pt(0.0, 0.0),
        pt(4000.0, 0.0),
        LadoReferencia::Esquerdo,
    );
    let g = reconhecer(
        &c2.projeto,
        c2.nivel,
        &amostrar_pontos(pt(0.0, 0.0), pt(4000.0, 0.0)),
        5.0,
        22.5,
    );
    assert_eq!(g, Gesto::Parede);
}

/// Item 6: os traços de parede de `tests/croqui.rs` (ver o cabeçalho de `tests/dados/regressao-paredes.txt`)
/// são reconhecidos como parede, nos cinco pares reais: 100%.
#[test]
fn regressao_dos_tracos_do_croqui_todos_sao_parede() {
    const TEXTO: &str = include_str!("dados/regressao-paredes.txt");
    let mut projetos: Vec<Vec<(PontoPlanta, PontoPlanta, LadoReferencia)>> = Vec::new();
    let mut tracos: Vec<(usize, Vec<PontoPlanta>)> = Vec::new();
    for linha in TEXTO
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
    {
        let mut partes = linha.split_whitespace();
        match partes.next() {
            Some("P") => projetos.push(Vec::new()),
            Some("w") => {
                let v: Vec<&str> = partes.collect();
                assert_eq!(v.len(), 6, "{linha}");
                let num = |i: usize| -> f64 { v[i].parse().expect("número") };
                // `comum::parede` usa a espessura de 150 mm, a dos traços de tests/croqui.rs.
                assert_eq!(num(4), comum::ESPESSURA, "espessura: {linha}");
                let lado = match v[5] {
                    "E" => LadoReferencia::Esquerdo,
                    "C" => LadoReferencia::Centro,
                    "D" => LadoReferencia::Direito,
                    outro => panic!("lado desconhecido {outro}"),
                };
                projetos.last_mut().expect("parede antes de projeto").push((
                    pt(num(0), num(1)),
                    pt(num(2), num(3)),
                    lado,
                ));
            }
            Some("t") => {
                let id: usize = partes.next().expect("id").parse().expect("id");
                let (mut x, mut y) = (0i64, 0i64);
                let mut pontos = Vec::new();
                for (i, par) in partes.enumerate() {
                    let (a, b) = par.split_once(',').expect("ponto");
                    let (a, b): (i64, i64) = (a.parse().expect("x"), b.parse().expect("y"));
                    if i == 0 {
                        x = a;
                        y = b;
                    } else {
                        x += a;
                        y += b;
                    }
                    pontos.push(pt(x as f64, y as f64));
                }
                tracos.push((id, pontos));
            }
            outro => panic!("linha desconhecida: {outro:?}"),
        }
    }
    assert_eq!(tracos.len(), 595, "traços gravados");
    let mut reconhecidos = 0usize;
    for (id, pontos) in &tracos {
        let mut c = cena();
        for (a, b, lado) in &projetos[id - 1] {
            let _ = parede(&mut c, *a, *b, *lado);
        }
        for &(tol, enc) in &PARES {
            let g = reconhecer(&c.projeto, c.nivel, pontos, tol, enc);
            assert_eq!(
                g,
                Gesto::Parede,
                "traço do projeto {id}, tol {tol}, enc {enc}"
            );
            reconhecidos += 1;
        }
    }
    println!(
        "regressão: {} traços x {} pares = {reconhecidos} reconhecimentos, todos parede",
        tracos.len(),
        PARES.len()
    );
}

#[test]
fn zoom_nao_muda_quem_e_parede() {
    // Parede de 4 m desenhada com tremor até o zoom: nunca vira gesto em nenhum dos cinco pares.
    for (tol, enc) in PARES {
        for semente in 1..=SEMENTES {
            let mut c = cena();
            let _ = parede(
                &mut c,
                pt(0.0, 0.0),
                pt(4000.0, 0.0),
                LadoReferencia::Centro,
            );
            let pontos = com_tremor(
                &amostrar_pontos(pt(500.0, 0.0), pt(3500.0, 0.0)),
                semente,
                tol,
            );
            let g = reconhecer(&c.projeto, c.nivel, &pontos, tol, enc);
            assert_eq!(g, Gesto::Parede, "tol {tol}, semente {semente}");
        }
    }
}

#[test]
fn porta_gravada_bate_com_o_simbolo_da_planta_nas_24_combinacoes() {
    // A porta é desenhada por um arco (ou pelo símbolo do projetista). Gravada, o `cad2d` tem de desenhar
    // a dobradiça na ponta certa e a folha para o lado do arco. São 3 lados × 2 sentidos da parede × 2
    // sentidos do traço × 2 lados, para cada forma.
    let formas = [
        Forma::PortaArco { corda: 900.0 },
        Forma::PortaSimbolo {
            largura: 900.0,
            desde_face: false,
        },
    ];
    for forma in formas {
        let mut combinacoes = 0usize;
        for &lado in &LADOS {
            for parede_invertida in [false, true] {
                for sigma in [1.0, -1.0] {
                    for traco_invertido in [false, true] {
                        combinacoes += 1;
                        let (mut c, id, q) = cenario(0.0, lado, parede_invertida);
                        let pontos =
                            traco_na_planta(forma, &q, lado, sigma, traco_invertido, 5.0, None);
                        let g = reconhecer(&c.projeto, c.nivel, &pontos, 5.0, 22.5);
                        let Gesto::Porta {
                            parede,
                            dobradica,
                            centro,
                            largura,
                            lado: ponta,
                            ..
                        } = g
                        else {
                            panic!("{} não virou porta: {g:?}", forma.nome());
                        };
                        assert_eq!(parede, id);
                        let (id_porta, frase, _) =
                            inserir(&mut c.projeto, c.nivel, &g, Fase::Existente)
                                .expect("porta cabe");
                        assert_eq!(frase, format!("Porta de {largura:.0} mm."));
                        let na_planta = porta_na_planta(&c, id_porta.uuid(), id);
                        let (sc, _) = q.local(centro);
                        let (sd, _) = q.local(dobradica);
                        let (_, dl) = q.local(ponta);
                        let hinge_esperada = match forma {
                            Forma::PortaArco { corda } if traco_invertido => 1000.0 + corda,
                            _ => 1000.0,
                        };
                        let ctx = format!(
                            "{} lado {lado:?} parede_invertida {parede_invertida} sigma {sigma} traço_invertido {traco_invertido}",
                            forma.nome()
                        );
                        assert!(
                            (sd - hinge_esperada).abs() < 1.0,
                            "{ctx}: dobradiça do gesto em {sd}"
                        );
                        assert!(
                            (na_planta.dobradica_no_eixo - hinge_esperada).abs() < 1.0,
                            "{ctx}: dobradiça na planta em {}",
                            na_planta.dobradica_no_eixo
                        );
                        assert!(
                            (na_planta.vao.0 - (sc - largura / 2.0)).abs() < 1.0
                                && (na_planta.vao.1 - (sc + largura / 2.0)).abs() < 1.0,
                            "{ctx}: vão na planta {:?}",
                            na_planta.vao
                        );
                        assert!(
                            na_planta.abertura.signum() == dl.signum() && dl.abs() > 100.0,
                            "{ctx}: folha na planta {} e lado do arco {dl}",
                            na_planta.abertura
                        );
                    }
                }
            }
        }
        assert_eq!(combinacoes, 24);
    }
}

#[test]
fn janela_gravada_tem_a_largura_e_o_centro_do_traco() {
    let (mut c, id, q) = cenario(30.0, LadoReferencia::Centro, false);
    let pontos = traco_na_planta(
        Forma::Janela { largura: 1200.0 },
        &q,
        LadoReferencia::Centro,
        1.0,
        false,
        5.0,
        None,
    );
    let g = reconhecer(&c.projeto, c.nivel, &pontos, 5.0, 22.5);
    let (id_ab, frase, _) = inserir(&mut c.projeto, c.nivel, &g, Fase::Existente).expect("janela");
    assert_eq!(frase, "Janela de 1200 mm.");
    let ab = c.projeto.aberturas().obter(id_ab).expect("abertura");
    assert_eq!(ab.parede, id);
    assert_eq!(ab.tipo, TipoAbertura::Janela);
    assert!((ab.largura - 1200.0).abs() < 1e-9);
    assert!((ab.posicao - 1000.0).abs() < 1.0, "posição {}", ab.posicao);
}

#[test]
fn janela_fora_dos_limites_de_tamanho_e_parede() {
    // 250 mm ao longo da parede: menos que os 300 mínimos.
    let (c, _, q) = cenario(0.0, LadoReferencia::Centro, false);
    let pontos = na_planta(
        &q,
        &amostrar(
            &[
                (1000.0, -200.0),
                (1250.0, -200.0),
                (1250.0, 200.0),
                (1000.0, 200.0),
                (1000.0, -200.0),
            ],
            40.0,
        ),
    );
    assert_eq!(
        reconhecer(&c.projeto, c.nivel, &pontos, 5.0, 22.5),
        Gesto::Parede
    );
}

#[test]
fn um_passo_de_desfazer_devolve_o_projeto() {
    let (mut c, _, q) = cenario(0.0, LadoReferencia::Centro, false);
    let antes = c.projeto.clone();
    let pontos = traco_na_planta(
        Forma::PortaArco { corda: 900.0 },
        &q,
        LadoReferencia::Centro,
        1.0,
        false,
        5.0,
        None,
    );
    let g = reconhecer(&c.projeto, c.nivel, &pontos, 5.0, 22.5);
    let (_, _, reg) = inserir(&mut c.projeto, c.nivel, &g, Fase::Existente).expect("porta");
    assert_ne!(c.projeto, antes);
    let mut historico = Historico::novo(10);
    historico.registrar(reg);
    historico.desfazer(&mut c.projeto).expect("desfazer");
    assert_eq!(c.projeto, antes);
}

#[test]
fn recusas_nao_mudam_o_projeto() {
    let (mut c, id, q) = cenario(0.0, LadoReferencia::Centro, false);
    // Janela de 2400 deixa 500 mm de cada lado: nenhuma folha de 900 cabe (e a posição livre não ajuda).
    abertura(&mut c, id, TipoAbertura::Janela, 800.0, 2400.0);
    let antes = c.projeto.clone();
    // Porta de 900 que não cabe no trecho.
    let pontos = traco_na_planta(
        Forma::PortaArco { corda: 900.0 },
        &q,
        LadoReferencia::Centro,
        1.0,
        false,
        5.0,
        None,
    );
    let g = reconhecer(&c.projeto, c.nivel, &pontos, 5.0, 22.5);
    assert!(matches!(g, Gesto::Porta { .. }), "{g:?}");
    assert!(inserir(&mut c.projeto, c.nivel, &g, Fase::Existente).is_err());
    assert_eq!(c.projeto, antes);
    // Parede e apagar não são abertura.
    assert!(inserir(&mut c.projeto, c.nivel, &Gesto::Parede, Fase::Existente).is_err());
    let apagar = Gesto::Apagar {
        item: Item::Parede(id),
    };
    assert!(inserir(&mut c.projeto, c.nivel, &apagar, Fase::Existente).is_err());
    assert_eq!(c.projeto, antes);
}

#[test]
fn rabisco_sobre_abertura_apaga_a_abertura() {
    let (mut c, id, q) = cenario(0.0, LadoReferencia::Centro, false);
    let ab = abertura(&mut c, id, TipoAbertura::Porta, 1000.0, 900.0);
    // Seis passadas centradas no vão (1000 a 1900): as seis travessias caem na porta.
    let pontos = na_planta(&q, &amostrar(&zigzag(1450.0, 1.0, 6, 0.0, 5.0), 40.0));
    let g = reconhecer(&c.projeto, c.nivel, &pontos, 5.0, 22.5);
    assert_eq!(
        g,
        Gesto::Apagar {
            item: Item::Abertura(ab)
        }
    );
}

#[test]
fn ida_e_volta_e_parede() {
    let (c, _, q) = cenario(0.0, LadoReferencia::Centro, false);
    let pontos = na_planta(
        &q,
        &amostrar(&[(1500.0, 400.0), (1500.0, -400.0), (1500.0, 400.0)], 40.0),
    );
    assert_eq!(
        reconhecer(&c.projeto, c.nivel, &pontos, 5.0, 22.5),
        Gesto::Parede
    );
    // Uma passada de ida e volta sobre a mesma linha: uma travessia só, nunca rabisco.
    let pontos2 = na_planta(
        &q,
        &amostrar(&[(1500.0, 0.0), (1600.0, 0.0), (1500.0, 0.0)], 20.0),
    );
    assert_eq!(
        reconhecer(&c.projeto, c.nivel, &pontos2, 5.0, 22.5),
        Gesto::Parede
    );
}

#[test]
fn entrada_ruim_e_parede_sem_panico() {
    let c = cena();
    let nan = PontoPlanta::novo(f64::NAN, 0.0);
    assert_eq!(
        reconhecer(&c.projeto, c.nivel, &[], 5.0, 22.5),
        Gesto::Parede
    );
    assert_eq!(
        reconhecer(&c.projeto, c.nivel, &[pt(0.0, 0.0)], 5.0, 22.5),
        Gesto::Parede
    );
    assert_eq!(
        reconhecer(&c.projeto, c.nivel, &[nan, pt(1.0, 1.0)], 5.0, 22.5),
        Gesto::Parede
    );
    assert_eq!(
        reconhecer(&c.projeto, c.nivel, &[pt(1.0, 1.0); 10], 5.0, 22.5),
        Gesto::Parede
    );
    assert_eq!(
        reconhecer(
            &c.projeto,
            c.nivel,
            &[pt(0.0, 0.0), pt(9.0, 9.0)],
            f64::NAN,
            22.5
        ),
        Gesto::Parede
    );
    assert_eq!(
        reconhecer(
            &c.projeto,
            c.nivel,
            &[pt(0.0, 0.0), pt(9.0, 9.0)],
            0.0,
            22.5
        ),
        Gesto::Parede
    );
    let muitos: Vec<PontoPlanta> = (0..20_001).map(|i| pt(i as f64, 0.0)).collect();
    assert_eq!(
        reconhecer(&c.projeto, c.nivel, &muitos, 5.0, 22.5),
        Gesto::Parede
    );
}

/// Gerador de números pseudoaleatórios (semente fixa), para os traços sem forma.
struct Sorte(u64);

impl Sorte {
    fn prox(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1442695040888963407);
        self.0 >> 11
    }

    fn real(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (self.prox() as f64 / (1u64 << 53) as f64) * (hi - lo)
    }
}

#[test]
fn dois_mil_tracos_aleatorios_sem_panico() {
    let mut c = cena();
    let _ = parede(
        &mut c,
        pt(0.0, 0.0),
        pt(4000.0, 0.0),
        LadoReferencia::Centro,
    );
    let _ = parede(
        &mut c,
        pt(0.0, 0.0),
        pt(0.0, 3000.0),
        LadoReferencia::Esquerdo,
    );
    // Entradas inválidas (tolerância ou encaixe fora do real): o resultado é parede e não entra na conta.
    const INVALIDOS: [(f64, f64); 4] = [(0.0, 22.5), (-1.0, 90.0), (f64::NAN, 180.0), (5.0, -2.0)];
    let mut sorte = Sorte(12345);
    // Contagem só dos traços válidos: parede, porta, janela, apagar.
    let mut contagem = [0usize; 4];
    let mut validos = 0usize;
    for _ in 0..2000 {
        let n = (sorte.prox() % 60) as usize;
        let pontos: Vec<PontoPlanta> = (0..n)
            .map(|_| {
                let escolha = sorte.prox() % 20;
                if escolha == 0 {
                    PontoPlanta::novo(f64::NAN, sorte.real(-1.0, 1.0))
                } else if escolha == 1 {
                    PontoPlanta::novo(0.0, 0.0)
                } else {
                    PontoPlanta::novo(sorte.real(-5000.0, 5000.0), sorte.real(-5000.0, 5000.0))
                }
            })
            .collect();
        let k = (sorte.prox() % 9) as usize;
        let (tol, enc) = if k < 5 { PARES[k] } else { INVALIDOS[k - 5] };
        let valido = n >= 2
            && pontos.iter().all(|p| p.e_finito())
            && tol.is_finite()
            && tol > 0.0
            && enc.is_finite()
            && enc >= 0.0;
        let g = reconhecer(&c.projeto, c.nivel, &pontos, tol, enc);
        if !valido {
            assert_eq!(g, Gesto::Parede, "entrada inválida tem de ser parede");
            continue;
        }
        validos += 1;
        let i = match g {
            Gesto::Parede => 0,
            Gesto::Porta { .. } => 1,
            Gesto::Janela { .. } => 2,
            Gesto::Apagar { .. } => 3,
        };
        contagem[i] += 1;
    }
    let pct = |x: usize| 100.0 * x as f64 / validos.max(1) as f64;
    println!("aleatórios válidos: {validos} de 2000 (o resto é entrada inválida e saiu parede)");
    println!(
        "porcentagem por gesto: parede {:.1}% ({}), porta {:.1}% ({}), janela {:.1}% ({}), apagar {:.1}% ({})",
        pct(contagem[0]),
        contagem[0],
        pct(contagem[1]),
        contagem[1],
        pct(contagem[2]),
        contagem[2],
        pct(contagem[3]),
        contagem[3]
    );
    assert!(validos > 0, "nenhum traço válido no aleatório");
}

#[test]
fn trezentas_paredes_no_relatorio_de_tempo() {
    let mut c = cena();
    for i in 0..300 {
        let x = (i % 20) as f64 * 5000.0;
        let y = (i / 20) as f64 * 5000.0;
        let _ = parede(&mut c, pt(x, y), pt(x + 4000.0, y), LadoReferencia::Centro);
    }
    let q = Quadro::da_parede(pt(0.0, 0.0), pt(4000.0, 0.0));
    let pontos = na_planta(
        &q,
        &trilha(
            Forma::PortaArco { corda: 900.0 },
            LadoReferencia::Centro,
            1.0,
            5.0,
        ),
    );
    let inicio = Instant::now();
    let mut gestos = 0;
    for _ in 0..10 {
        if matches!(
            reconhecer(&c.projeto, c.nivel, &pontos, 5.0, 22.5),
            Gesto::Porta { .. }
        ) {
            gestos += 1;
        }
    }
    println!(
        "300 paredes: 10 reconhecimentos de porta em {:?} (portas: {gestos})",
        inicio.elapsed()
    );
    assert!(gestos >= 1);
}

#[test]
fn nao_depende_da_ordem_dos_ids() {
    // Mesmo projeto com as paredes criadas em ordem diferente: o gesto é o mesmo (pela geometria).
    let mut a = cena();
    let p1 = parede(
        &mut a,
        pt(0.0, 0.0),
        pt(4000.0, 0.0),
        LadoReferencia::Centro,
    );
    let p2 = parede(
        &mut a,
        pt(0.0, 3000.0),
        pt(4000.0, 3000.0),
        LadoReferencia::Centro,
    );
    let mut b = cena();
    let q2 = parede(
        &mut b,
        pt(0.0, 3000.0),
        pt(4000.0, 3000.0),
        LadoReferencia::Centro,
    );
    let q1 = parede(
        &mut b,
        pt(0.0, 0.0),
        pt(4000.0, 0.0),
        LadoReferencia::Centro,
    );
    let _ = (p1, p2, q1, q2);
    let q = Quadro::da_parede(pt(0.0, 0.0), pt(4000.0, 0.0));
    let pontos = traco_na_planta(
        Forma::PortaSimbolo {
            largura: 900.0,
            desde_face: false,
        },
        &q,
        LadoReferencia::Centro,
        1.0,
        false,
        5.0,
        None,
    );
    let ga = reconhecer(&a.projeto, a.nivel, &pontos, 5.0, 22.5);
    let gb = reconhecer(&b.projeto, b.nivel, &pontos, 5.0, 22.5);
    let geo = |g: Gesto, pr: &Projeto| match g {
        Gesto::Porta {
            parede,
            centro,
            largura,
            ..
        } => {
            let w = pr.paredes().obter(parede).expect("parede");
            Some((
                w.inicio.x, w.inicio.y, w.fim.x, w.fim.y, centro.x, centro.y, largura,
            ))
        }
        _ => None,
    };
    assert!(geo(ga, &a.projeto).is_some());
    assert_eq!(geo(ga, &a.projeto), geo(gb, &b.projeto));
}

fn amostrar_pontos(a: PontoPlanta, b: PontoPlanta) -> Vec<PontoPlanta> {
    let c = (b.x - a.x).hypot(b.y - a.y);
    let n = (c / 40.0).ceil().max(1.0) as usize;
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            PontoPlanta::novo(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
        })
        .collect()
}

/// Nomes das etiquetas da abertura gravada pelo gesto, na ordem em que ela as leva.
fn nomes_da_abertura_gravada(c: &Cena, id: Id<Abertura>) -> Vec<String> {
    c.projeto
        .aberturas()
        .obter(id)
        .expect("abertura")
        .etiquetas
        .iter()
        .map(|e| {
            c.projeto
                .etiquetas()
                .obter(*e)
                .expect("etiqueta")
                .nome
                .clone()
        })
        .collect()
}

#[test]
fn porta_e_janela_pelos_gestos_nascem_com_as_marcas_a_definir() {
    // Porta: só a marca da altura. Janela: a da altura e a do peitoril, nessa ordem.
    let (mut c, _, q) = cenario(0.0, LadoReferencia::Centro, false);
    let pontos = traco_na_planta(
        Forma::PortaArco { corda: 900.0 },
        &q,
        LadoReferencia::Centro,
        1.0,
        false,
        5.0,
        None,
    );
    let g = reconhecer(&c.projeto, c.nivel, &pontos, 5.0, 22.5);
    let (id_porta, _, _) = inserir(&mut c.projeto, c.nivel, &g, Fase::Existente).expect("porta");
    assert_eq!(
        nomes_da_abertura_gravada(&c, id_porta),
        vec![ETIQUETA_A_DEFINIR_ALTURA]
    );

    let (mut c, _, q) = cenario(0.0, LadoReferencia::Centro, false);
    let pontos = traco_na_planta(
        Forma::Janela { largura: 1200.0 },
        &q,
        LadoReferencia::Centro,
        1.0,
        false,
        5.0,
        None,
    );
    let g = reconhecer(&c.projeto, c.nivel, &pontos, 5.0, 22.5);
    let (id_janela, _, _) = inserir(&mut c.projeto, c.nivel, &g, Fase::Existente).expect("janela");
    assert_eq!(
        nomes_da_abertura_gravada(&c, id_janela),
        vec![ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL]
    );
}
