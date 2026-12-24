//! Geradores de traço e cenários comuns aos testes do croqui (`tests/gestos.rs`). Os testes que já
//! existem em `tests/croqui.rs` e `tests/itens.rs` não usam este módulo.

#![allow(dead_code)]

use modelo::{
    Abertura, Ambiente, Fase, Id, LadoPorta, LadoReferencia, Nivel, Parede, PontoPlanta, Projeto,
    SentidoAbertura, TipoAbertura,
};

pub const ESPESSURA: f64 = 150.0;

pub fn pt(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta::novo(x, y)
}

/// Uma planta com um nível "Térreo" e um ambiente "Sala" nele.
pub struct Cena {
    pub projeto: Projeto,
    pub amb: Id<Ambiente>,
    pub nivel: Id<Nivel>,
}

pub fn cena() -> Cena {
    let mut projeto = Projeto::novo("teste");
    let nivel = Id::novo();
    let amb = Id::novo();
    projeto
        .transacao("montar", |tx| {
            tx.inserir_com_id(
                nivel,
                Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                },
            )?;
            tx.inserir_com_id(
                amb,
                Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                    codigo: 0,
                },
            )?;
            Ok(())
        })
        .expect("cena");
    Cena {
        projeto,
        amb,
        nivel,
    }
}

/// Insere uma parede de `a` a `b` (espessura 150, altura 2700) no ambiente da cena.
pub fn parede(c: &mut Cena, a: PontoPlanta, b: PontoPlanta, lado: LadoReferencia) -> Id<Parede> {
    let (amb, nivel) = (c.amb, c.nivel);
    c.projeto
        .transacao("parede", |tx| {
            Ok(tx.inserir(Parede {
                ambiente: amb,
                nivel: Some(nivel),
                inicio: a,
                fim: b,
                espessura: ESPESSURA,
                altura: 2700.0,
                lado_referencia: lado,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            }))
        })
        .expect("parede")
        .0
}

/// Insere uma abertura numa parede direto no modelo (para montar cenários).
pub fn abertura(
    c: &mut Cena,
    parede: Id<Parede>,
    tipo: TipoAbertura,
    posicao: f64,
    largura: f64,
) -> Id<Abertura> {
    let sentido = (tipo == TipoAbertura::Porta).then_some(SentidoAbertura {
        dobradica: LadoPorta::Esquerda,
        abre_para_referencia: true,
    });
    c.projeto
        .transacao("abertura", |tx| {
            Ok(tx.inserir(Abertura {
                parede,
                tipo,
                posicao,
                largura,
                altura: 2100.0,
                peitoril: 0.0,
                sentido,
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            }))
        })
        .expect("abertura")
        .0
}

/// O quadro de uma parede: a origem no início, a direção (início → fim) e a normal à esquerda.
/// `ponto(s, d)` leva uma coordenada da parede (mm ao longo, mm na normal) para a planta.
#[derive(Clone, Copy)]
pub struct Quadro {
    pub origem: PontoPlanta,
    pub u: (f64, f64),
    pub n: (f64, f64),
}

impl Quadro {
    pub fn da_parede(a: PontoPlanta, b: PontoPlanta) -> Self {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let c = dx.hypot(dy);
        let u = (dx / c, dy / c);
        Self {
            origem: a,
            u,
            n: (-u.1, u.0),
        }
    }

    pub fn ponto(&self, s: f64, d: f64) -> PontoPlanta {
        PontoPlanta::novo(
            self.origem.x + self.u.0 * s + self.n.0 * d,
            self.origem.y + self.u.1 * s + self.n.1 * d,
        )
    }

    /// Coordenadas (s, d) de um ponto da planta nesta parede.
    pub fn local(&self, p: PontoPlanta) -> (f64, f64) {
        let (rx, ry) = (p.x - self.origem.x, p.y - self.origem.y);
        (rx * self.u.0 + ry * self.u.1, rx * self.n.0 + ry * self.n.1)
    }
}

/// Faixa do corpo da parede, em d (mm na normal), pelo lado de referência.
pub fn corpo(lado: LadoReferencia) -> (f64, f64) {
    match lado {
        LadoReferencia::Esquerdo => (-ESPESSURA, 0.0),
        LadoReferencia::Direito => (0.0, ESPESSURA),
        LadoReferencia::Centro => (-ESPESSURA / 2.0, ESPESSURA / 2.0),
    }
}

/// Gerador de tremor de semente fixa, em `[-amp, amp]`.
pub struct Tremor {
    semente: u64,
    amp: f64,
}

impl Tremor {
    pub fn novo(semente: u64, amp: f64) -> Self {
        Self { semente, amp }
    }

    pub fn proximo(&mut self) -> f64 {
        self.semente = self
            .semente
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1442695040888963407);
        let u = (self.semente >> 11) as f64 / (1u64 << 53) as f64;
        (u * 2.0 - 1.0) * self.amp
    }
}

/// Tremor em cada ponta de `pontos`: cada coordenada até `amp / sqrt(2)`, então a distância do ponto
/// original é no máximo `amp`.
pub fn com_tremor(pontos: &[PontoPlanta], semente: u64, amp: f64) -> Vec<PontoPlanta> {
    let mut t = Tremor::novo(semente, amp / std::f64::consts::SQRT_2);
    pontos
        .iter()
        .map(|p| PontoPlanta::novo(p.x + t.proximo(), p.y + t.proximo()))
        .collect()
}

/// Amostra um caminho de (s, d) em passos de no máximo `passo` mm, sem repetir o último ponto.
pub fn amostrar(vertices: &[(f64, f64)], passo: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for w in vertices.windows(2) {
        let (a, b) = (w[0], w[1]);
        let c = (b.0 - a.0).hypot(b.1 - a.1);
        let n = (c / passo).ceil().max(1.0) as usize;
        for i in 0..n {
            let t = i as f64 / n as f64;
            out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
    }
    if let Some(&ult) = vertices.last() {
        out.push(ult);
    }
    out
}

/// Arco de circunferência em (s, d): do ângulo `ini` ao `fim` (graus), centro `(cs, cd)`, raio `r`,
/// com `passo_graus` de amostragem. Ângulos em graus, no plano (s, d).
pub fn arco(cs: f64, cd: f64, r: f64, ini: f64, fim: f64, passo_graus: f64) -> Vec<(f64, f64)> {
    let n = ((fim - ini).abs() / passo_graus).ceil().max(1.0) as usize;
    (0..=n)
        .map(|i| {
            let a = (ini + (fim - ini) * i as f64 / n as f64).to_radians();
            (cs + r * a.cos(), cd + r * a.sin())
        })
        .collect()
}

/// Projeta os pontos (s, d) na planta com a parede `q`.
pub fn na_planta(q: &Quadro, locais: &[(f64, f64)]) -> Vec<PontoPlanta> {
    locais.iter().map(|&(s, d)| q.ponto(s, d)).collect()
}

/// Inverte a ordem do traço (o desenho feito no sentido contrário).
pub fn invertido(pontos: &[PontoPlanta]) -> Vec<PontoPlanta> {
    pontos.iter().rev().copied().collect()
}

/// A porta como sai na planta do `cad2d`, em mm, medida no eixo da parede.
pub struct PortaNaPlanta {
    /// Centro do arco: a dobradiça, na planta.
    pub dobradica: (f64, f64),
    /// Dobradiça ao longo do eixo, em mm a partir do início da parede.
    pub dobradica_no_eixo: f64,
    /// Vão ao longo do eixo (menor e maior coordenada).
    pub vao: (f64, f64),
    /// Distância com sinal, na normal do eixo, do centro do arco à ponta da folha aberta.
    pub abertura: f64,
}

/// Lê na planta do `cad2d` o arco de giro da porta e o mede no eixo da parede `parede`. A ponta fechada é
/// a do arco sobre o eixo; a aberta, a que está mais longe dele.
pub fn porta_na_planta(c: &Cena, porta: modelo::Uuid, parede: Id<Parede>) -> PortaNaPlanta {
    let vista = cad2d::vistas::gerar_planta(
        &c.projeto,
        cad2d::vistas::Escopo::Ambiente(c.amb),
        &cad2d::vistas::ParametrosVista::default(),
    );
    let arcos: Vec<modelo::Arco> = vista
        .documento
        .modelo
        .iter()
        .filter(|e| vista.origens.get(&e.id) == Some(&porta))
        .filter_map(|e| match &e.forma {
            modelo::Forma2D::Arco(a) => Some(a.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(arcos.len(), 1, "a porta tem um arco de giro: {arcos:?}");
    let arco = &arcos[0];
    let w = c.projeto.paredes().obter(parede).expect("parede");
    let q = Quadro::da_parede(w.inicio, w.fim);
    let centro = (arco.centro.x, arco.centro.y);
    let ponta = |graus: f64| {
        let a = graus.to_radians();
        (
            centro.0 + arco.raio * a.cos(),
            centro.1 + arco.raio * a.sin(),
        )
    };
    let no_eixo = |p: (f64, f64)| {
        let l = q.local(PontoPlanta::novo(p.0, p.1));
        l.0
    };
    let na_normal = |p: (f64, f64)| {
        let l = q.local(PontoPlanta::novo(p.0, p.1));
        l.1
    };
    let (a, b) = (ponta(arco.angulo_inicio), ponta(arco.angulo_fim));
    let (aberta, fechada) = if na_normal(a).abs() >= na_normal(b).abs() {
        (a, b)
    } else {
        (b, a)
    };
    let (s_fechada, s_dobradica) = (no_eixo(fechada), no_eixo(centro));
    PortaNaPlanta {
        dobradica: centro,
        dobradica_no_eixo: s_dobradica,
        vao: (s_fechada.min(s_dobradica), s_fechada.max(s_dobradica)),
        abertura: na_normal(aberta),
    }
}
