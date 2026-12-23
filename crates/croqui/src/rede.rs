//! Rede de nós e trechos das paredes de um nível.
//!
//! Nós não são gravados: são deduzidos das paredes a cada uso, para que não exista uma segunda
//! verdade que possa discordar do desenho. Regras (em mm):
//!
//! - Duas pontas a até 1 mm são o mesmo nó (o da primeira ponta, na ordem das paredes por `Id`).
//! - Ponta a até 1 mm do eixo de outra parede, no meio dela, cria nó em T sobre esse eixo.
//! - Ponta a até 1 mm de uma face do corpo de outra parede também é T: o nó fica na projeção no
//!   eixo, e o nó guarda a ponta original (o vetor da ponta até o nó é `nó − ponta`).
//! - Eixos que se cruzam no meio criam nó em X.
//!
//! Trecho é o pedaço de parede entre dois nós seguidos.

use modelo::{Ambiente, Fase, Id, LadoReferencia, Nivel, Parede, PontoPlanta, Projeto};

/// Distância, em mm, para duas pontas serem o mesmo nó, e para uma ponta encostar em eixo ou face.
pub const RAIO_DO_NO: f64 = 1.0;

/// Comprimento mínimo de parede para entrar na rede (paredes menores são ruído).
const COMPRIMENTO_MINIMO_DA_PAREDE: f64 = 1.0;

/// Folga, em graus, para duas paredes serem da mesma direção (módulo 90°).
const FOLGA_DA_DIRECAO_GRAUS: f64 = 0.01;

/// Diferença circular entre dois ângulos em graus, módulo 90° (0 a 45).
fn diferenca_circular_90(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(90.0);
    d.min(90.0 - d)
}

/// Desvio com sinal de `b` em relação a `a`, módulo 90°, no intervalo de −45° a 45°.
fn desvio_90(a: f64, b: f64) -> f64 {
    let d = (b - a).rem_euclid(90.0);
    if d > 45.0 { d - 90.0 } else { d }
}

/// Parede da rede: o que a conta precisa, sem o restante do `Parede`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParedeDaRede {
    pub id: Id<Parede>,
    pub ambiente: Id<Ambiente>,
    pub inicio: PontoPlanta,
    pub fim: PontoPlanta,
    pub comprimento: f64,
    /// Direção unitária, de `inicio` para `fim`.
    pub direcao: (f64, f64),
    pub espessura: f64,
    pub lado: LadoReferencia,
}

impl ParedeDaRede {
    /// Da parede do modelo. `None` se o comprimento é menor que 1 mm ou algum valor não é finito.
    fn de_parede(id: Id<Parede>, p: &Parede) -> Option<Self> {
        let valores = [p.inicio.x, p.inicio.y, p.fim.x, p.fim.y, p.espessura];
        if !valores.iter().all(|v| v.is_finite()) {
            return None;
        }
        let comprimento = (p.fim.x - p.inicio.x).hypot(p.fim.y - p.inicio.y);
        if comprimento <= COMPRIMENTO_MINIMO_DA_PAREDE {
            return None;
        }
        Some(Self {
            id,
            ambiente: p.ambiente,
            inicio: p.inicio,
            fim: p.fim,
            comprimento,
            direcao: (
                (p.fim.x - p.inicio.x) / comprimento,
                (p.fim.y - p.inicio.y) / comprimento,
            ),
            espessura: p.espessura.max(0.0),
            lado: p.lado_referencia,
        })
    }

    /// Normal à esquerda da direção (`(-u.y, u.x)`): positivo é o lado esquerdo.
    pub fn normal(&self) -> (f64, f64) {
        (-self.direcao.1, self.direcao.0)
    }

    /// Ponto do eixo a `s` mm do início.
    pub fn ponto_em(&self, s: f64) -> PontoPlanta {
        PontoPlanta::novo(
            self.inicio.x + self.direcao.0 * s,
            self.inicio.y + self.direcao.1 * s,
        )
    }

    /// Faixa do corpo da parede, em distância com sinal ao eixo (lado esquerdo positivo).
    pub fn faixa_do_corpo(&self) -> (f64, f64) {
        let e = self.espessura;
        match self.lado {
            LadoReferencia::Esquerdo => (-e, 0.0),
            LadoReferencia::Direito => (0.0, e),
            LadoReferencia::Centro => (-e / 2.0, e / 2.0),
        }
    }
}

/// Nó da rede: a posição e as pontas de parede que caem nele.
#[derive(Clone, Debug, PartialEq)]
pub struct No {
    pub ponto: PontoPlanta,
    /// Pontas originais das paredes que param neste nó. Vazio nos nós de X e de T vindos de
    /// eixo cruzado.
    pub pontas: Vec<PontoPlanta>,
}

/// Pedaço de parede entre dois nós seguidos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trecho {
    pub parede: Id<Parede>,
    /// Início e fim do trecho, em mm a partir do início da parede.
    pub s0: f64,
    pub s1: f64,
    /// Índices, em `Rede::nos`, dos nós de início e de fim.
    pub de: usize,
    pub ate: usize,
    /// Direção unitária da parede.
    pub direcao: (f64, f64),
}

/// Rede de um nível: paredes (por `Id`), nós e trechos.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rede {
    paredes: Vec<ParedeDaRede>,
    nos: Vec<No>,
    trechos: Vec<Trecho>,
    /// Por parede (mesma ordem de `paredes`): o nó do início e o nó do fim.
    no_dos_extremos: Vec<[usize; 2]>,
}

fn distancia(a: PontoPlanta, b: PontoPlanta) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn cruz(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn raiz(pai: &mut [usize], mut i: usize) -> usize {
    while pai[i] != i {
        pai[i] = pai[pai[i]];
        i = pai[i];
    }
    i
}

/// Se `p` é um T para a parede `w`: no eixo, ou numa face do corpo, a mais de 1 mm das pontas.
/// Devolve a projeção no eixo.
fn t_sobre(p: PontoPlanta, w: &ParedeDaRede) -> Option<PontoPlanta> {
    let rel = (p.x - w.inicio.x, p.y - w.inicio.y);
    let s = rel.0 * w.direcao.0 + rel.1 * w.direcao.1;
    if s <= RAIO_DO_NO || s >= w.comprimento - RAIO_DO_NO {
        return None;
    }
    let d = rel.0 * w.normal().0 + rel.1 * w.normal().1;
    let (lo, hi) = w.faixa_do_corpo();
    let no_eixo = d.abs() <= RAIO_DO_NO;
    let na_face = (d - lo).abs() <= RAIO_DO_NO || (d - hi).abs() <= RAIO_DO_NO;
    (no_eixo || na_face).then(|| w.ponto_em(s))
}

impl Rede {
    /// Rede das paredes do nível `nivel`: o nível efetivo de cada parede é o próprio, o do
    /// ambiente, ou o mais baixo do projeto. Paredes `Demolir` ficam de fora, e as de todos os
    /// ambientes do nível entram.
    pub fn do_nivel(projeto: &Projeto, nivel: Id<Nivel>) -> Rede {
        let mais_baixo = projeto.vista().nivel_mais_baixo();
        Rede::do_nivel_com_mais_baixo(projeto, nivel, mais_baixo)
    }

    /// Como [`Rede::do_nivel`], mas com o nível que vale para as paredes sem nível (o "mais baixo").
    /// O croqui usa isto quando o projeto ainda não tem nível: o "Térreo" nasce na mesma transação e
    /// as paredes sem nível passam a ser dele.
    pub fn do_nivel_com_mais_baixo(
        projeto: &Projeto,
        nivel: Id<Nivel>,
        mais_baixo: Option<Id<Nivel>>,
    ) -> Rede {
        let vista = projeto.vista();
        let mut paredes: Vec<(Id<Parede>, &Parede)> = vista
            .paredes()
            .iter()
            .filter(|(_, p)| {
                p.fase != Fase::Demolir && vista.nivel_da_parede(p).or(mais_baixo) == Some(nivel)
            })
            .collect();
        paredes.sort_by_key(|(id, _)| *id);
        let da_rede = paredes
            .into_iter()
            .filter_map(|(id, p)| ParedeDaRede::de_parede(id, p))
            .collect();
        Rede::montar(da_rede)
    }

    /// Monta a rede a partir das paredes (ordenadas por `Id` aqui, para ser determinística).
    pub fn montar(mut paredes: Vec<ParedeDaRede>) -> Rede {
        paredes.sort_by_key(|p| p.id);
        let n = paredes.len();

        // 1. Pontas: a 2i é o início da parede i, a 2i+1 o fim. Pontas a até 1 mm são um grupo.
        let pontas: Vec<PontoPlanta> = paredes.iter().flat_map(|p| [p.inicio, p.fim]).collect();
        let mut pai: Vec<usize> = (0..2 * n).collect();
        for a in 0..2 * n {
            for b in 0..a {
                if distancia(pontas[a], pontas[b]) <= RAIO_DO_NO {
                    let (ra, rb) = (raiz(&mut pai, a), raiz(&mut pai, b));
                    if ra != rb {
                        pai[ra.max(rb)] = ra.min(rb);
                    }
                }
            }
        }
        // Grupos em ordem da primeira ponta (determinística).
        let mut grupos: Vec<Vec<usize>> = Vec::new();
        let mut indice_do_grupo: Vec<Option<usize>> = vec![None; 2 * n];
        for a in 0..2 * n {
            let r = raiz(&mut pai, a);
            match indice_do_grupo[r] {
                Some(g) => grupos[g].push(a),
                None => {
                    indice_do_grupo[r] = Some(grupos.len());
                    grupos.push(vec![a]);
                }
            }
        }

        let mut nos: Vec<No> = Vec::new();
        let mut no_da_ponta: Vec<usize> = vec![0; 2 * n];
        for grupo in &grupos {
            let rep = pontas[grupo[0]];
            let pontas_do_grupo: Vec<PontoPlanta> = grupo.iter().map(|&a| pontas[a]).collect();
            let paredes_do_grupo: Vec<usize> = grupo.iter().map(|&a| a / 2).collect();
            // T: a ponta do grupo está sobre outra parede (que não é uma das que param nele).
            let t = (0..n)
                .filter(|j| !paredes_do_grupo.contains(j))
                .find_map(|j| t_sobre(rep, &paredes[j]));
            let ponto = t.unwrap_or(rep);
            let indice = nos.len();
            nos.push(No {
                ponto,
                pontas: pontas_do_grupo,
            });
            for &a in grupo {
                no_da_ponta[a] = indice;
            }
        }

        // 2. Nós em X: eixos que se cruzam no meio de ambos.
        for i in 0..n {
            for j in (i + 1)..n {
                let (a, b) = (&paredes[i], &paredes[j]);
                let denom = cruz(a.direcao, b.direcao);
                if denom.abs() < 1e-9 {
                    continue;
                }
                let w = (b.inicio.x - a.inicio.x, b.inicio.y - a.inicio.y);
                let s = cruz(w, b.direcao) / denom;
                let t = cruz(w, a.direcao) / denom;
                let margem = RAIO_DO_NO;
                if s <= margem
                    || s >= a.comprimento - margem
                    || t <= margem
                    || t >= b.comprimento - margem
                {
                    continue;
                }
                let ponto = a.ponto_em(s);
                if !nos
                    .iter()
                    .any(|no| distancia(no.ponto, ponto) <= RAIO_DO_NO)
                {
                    nos.push(No {
                        ponto,
                        pontas: Vec::new(),
                    });
                }
            }
        }

        // 3. Trechos: em cada parede, os nós sobre o eixo, em ordem; cada par seguido vira trecho.
        let mut trechos = Vec::new();
        for (i, w) in paredes.iter().enumerate() {
            let mut marcas: Vec<(f64, usize)> = vec![(0.0, no_da_ponta[2 * i])];
            for (k, no) in nos.iter().enumerate() {
                if k == no_da_ponta[2 * i] || k == no_da_ponta[2 * i + 1] {
                    continue;
                }
                let rel = (no.ponto.x - w.inicio.x, no.ponto.y - w.inicio.y);
                let s = rel.0 * w.direcao.0 + rel.1 * w.direcao.1;
                let d = rel.0 * w.normal().0 + rel.1 * w.normal().1;
                if d.abs() <= RAIO_DO_NO && s > RAIO_DO_NO && s < w.comprimento - RAIO_DO_NO {
                    marcas.push((s, k));
                }
            }
            marcas.push((w.comprimento, no_da_ponta[2 * i + 1]));
            marcas.sort_by(|a, b| a.0.total_cmp(&b.0));
            for par in marcas.windows(2) {
                let ((s0, de), (s1, ate)) = (par[0], par[1]);
                if s1 - s0 > 1e-3 && de != ate {
                    trechos.push(Trecho {
                        parede: w.id,
                        s0,
                        s1,
                        de,
                        ate,
                        direcao: w.direcao,
                    });
                }
            }
        }

        let no_dos_extremos = (0..n)
            .map(|i| [no_da_ponta[2 * i], no_da_ponta[2 * i + 1]])
            .collect();
        Rede {
            paredes,
            nos,
            trechos,
            no_dos_extremos,
        }
    }

    /// As paredes da rede, em ordem de `Id`.
    pub fn paredes(&self) -> &[ParedeDaRede] {
        &self.paredes
    }

    /// Os nós, na ordem em que foram criados (determinística).
    pub fn nos(&self) -> &[No] {
        &self.nos
    }

    /// Os trechos, por parede e na ordem do eixo.
    pub fn trechos(&self) -> &[Trecho] {
        &self.trechos
    }

    /// A parede de `id`, se está na rede.
    pub fn parede(&self, id: Id<Parede>) -> Option<&ParedeDaRede> {
        self.paredes.iter().find(|p| p.id == id)
    }

    /// O nó de uma ponta da parede `id` (`fim` escolhe a ponta final). `None` se a parede não está
    /// na rede.
    pub fn no_da_ponta(&self, id: Id<Parede>, fim: bool) -> Option<usize> {
        let i = self.paredes.iter().position(|p| p.id == id)?;
        Some(self.no_dos_extremos[i][usize::from(fim)])
    }

    /// Direção dominante da rede, como vetor unitário.
    ///
    /// As paredes são agrupadas pela direção módulo 90° (duas estão no mesmo grupo se a diferença
    /// circular é de até 0,01°; a volta é tratada: 89,999° e 0,001° são o mesmo grupo). Ganha o grupo
    /// com a maior soma de comprimentos; empate: o mais perto do eixo X. A direção é a da primeira
    /// parede do grupo (por `Id`). Se ela está a menos de 1e-6 rad de X ou de Y, devolve exatamente
    /// X ou Y. `None` se a rede está vazia.
    pub fn direcao_dominante(&self) -> Option<(f64, f64)> {
        let angulos: Vec<(f64, f64)> = self
            .paredes
            .iter()
            .map(|w| {
                let graus = w.direcao.1.atan2(w.direcao.0).to_degrees();
                (graus.rem_euclid(90.0), w.comprimento)
            })
            .collect();
        // Grupos: (ângulo da primeira parede, soma dos comprimentos e soma ponderada dos desvios
        // ao ângulo da primeira, para a média), em ordem de primeira aparição.
        let mut grupos: Vec<(f64, f64, f64)> = Vec::new();
        for &(graus, comprimento) in &angulos {
            match grupos
                .iter_mut()
                .find(|(rep, _, _)| diferenca_circular_90(*rep, graus) <= FOLGA_DA_DIRECAO_GRAUS)
            {
                Some((rep, soma, desvio)) => {
                    *soma += comprimento;
                    *desvio += comprimento * desvio_90(*rep, graus);
                }
                None => grupos.push((graus, comprimento, 0.0)),
            }
        }
        // Média circular: cada grupo fica no ângulo da primeira parede mais a média dos desvios
        // (de −45° a 45°), e módulo 90°. Assim 89,999° e 0,001° dão 0° (a volta é do mesmo grupo).
        let grupos: Vec<(f64, f64)> = grupos
            .into_iter()
            .map(|(rep, soma, desvio)| ((rep + desvio / soma).rem_euclid(90.0), soma))
            .collect();
        let mut melhor: Option<(f64, f64)> = None;
        for &(rep, soma) in &grupos {
            let perto_de_x = diferenca_circular_90(rep, 0.0);
            let vence = match melhor {
                None => true,
                Some((msoma, mrep)) => {
                    soma > msoma || (soma == msoma && perto_de_x < diferenca_circular_90(mrep, 0.0))
                }
            };
            if vence {
                melhor = Some((soma, rep));
            }
        }
        let (_, rep) = melhor?;
        let limiar = 1e-6;
        let rad = rep.to_radians();
        if rad <= limiar {
            return Some((1.0, 0.0));
        }
        if std::f64::consts::FRAC_PI_2 - rad <= limiar {
            return Some((0.0, 1.0));
        }
        Some((rad.cos(), rad.sin()))
    }

    /// O nó mais perto de `ponto`, até `raio` mm (empate: o de menor índice).
    pub fn no_perto(&self, ponto: PontoPlanta, raio: f64) -> Option<usize> {
        let mut melhor: Option<(f64, usize)> = None;
        for (i, no) in self.nos.iter().enumerate() {
            let d = distancia(no.ponto, ponto);
            if d <= raio && melhor.is_none_or(|(md, _)| d < md) {
                melhor = Some((d, i));
            }
        }
        melhor.map(|(_, i)| i)
    }

    /// A parede mais perto de `ponto`, até `raio` mm, medida ao **corpo** (o retângulo da parede,
    /// de `faixa_do_corpo` por `comprimento`; zero se o ponto está dentro). Devolve o `Id`, o `s` da
    /// projeção no eixo (grampeado ao trecho da parede) e a projeção no eixo. Empate de distância: a
    /// de eixo mais perto; depois, a de menor `Id`.
    pub fn parede_perto(
        &self,
        ponto: PontoPlanta,
        raio: f64,
    ) -> Option<(Id<Parede>, f64, PontoPlanta)> {
        // (distância ao corpo, distância ao eixo, Id, s, projeção)
        let mut melhor: Option<(f64, f64, Id<Parede>, f64, PontoPlanta)> = None;
        for w in &self.paredes {
            let rel = (ponto.x - w.inicio.x, ponto.y - w.inicio.y);
            let s_bruto = rel.0 * w.direcao.0 + rel.1 * w.direcao.1;
            let d = rel.0 * w.normal().0 + rel.1 * w.normal().1;
            let s = s_bruto.clamp(0.0, w.comprimento);
            let (lo, hi) = w.faixa_do_corpo();
            let fora_em_s = (s_bruto - s).abs();
            let fora_em_n = (lo - d).max(d - hi).max(0.0);
            let d_corpo = fora_em_s.hypot(fora_em_n);
            let d_eixo = fora_em_s.hypot(d);
            if d_corpo <= raio {
                let vence = match melhor {
                    None => true,
                    Some((mc, me, ..)) => d_corpo < mc || (d_corpo == mc && d_eixo < me),
                };
                if vence {
                    melhor = Some((d_corpo, d_eixo, w.id, s, w.ponto_em(s)));
                }
            }
        }
        melhor.map(|(_, _, id, s, proj)| (id, s, proj))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pt(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    fn parede(
        amb: Id<Ambiente>,
        a: PontoPlanta,
        b: PontoPlanta,
        lado: LadoReferencia,
        espessura: f64,
    ) -> ParedeDaRede {
        let comprimento = distancia(a, b);
        ParedeDaRede {
            id: Id::novo(),
            ambiente: amb,
            inicio: a,
            fim: b,
            comprimento,
            direcao: ((b.x - a.x) / comprimento, (b.y - a.y) / comprimento),
            espessura,
            lado,
        }
    }

    fn com_ids(mut v: Vec<ParedeDaRede>) -> Vec<ParedeDaRede> {
        // Ids estáveis e crescentes: a ordem de criação dos testes.
        for (i, p) in v.iter_mut().enumerate() {
            p.id = Id::de_uuid(modelo::Uuid::from_u128(i as u128 + 1));
        }
        v
    }

    fn amb() -> Id<Ambiente> {
        Id::de_uuid(modelo::Uuid::from_u128(999))
    }

    fn retangulo(x: f64, y: f64, w: f64, h: f64) -> Vec<ParedeDaRede> {
        let a = amb();
        let e = 150.0;
        let l = LadoReferencia::Centro;
        vec![
            parede(a, pt(x, y), pt(x + w, y), l, e),
            parede(a, pt(x + w, y), pt(x + w, y + h), l, e),
            parede(a, pt(x + w, y + h), pt(x, y + h), l, e),
            parede(a, pt(x, y + h), pt(x, y), l, e),
        ]
    }

    #[test]
    fn retangulo_tem_quatro_nos_e_quatro_trechos() {
        let rede = Rede::montar(com_ids(retangulo(0.0, 0.0, 4000.0, 3000.0)));
        assert_eq!(rede.nos().len(), 4);
        // Cada parede tem só dois nós (as pontas): um trecho por parede.
        assert_eq!(rede.trechos().len(), 4);
    }

    #[test]
    fn l_tem_seis_nos() {
        let a = amb();
        let l = LadoReferencia::Centro;
        let v = vec![
            parede(a, pt(0.0, 0.0), pt(4000.0, 0.0), l, 150.0),
            parede(a, pt(4000.0, 0.0), pt(4000.0, 1500.0), l, 150.0),
            parede(a, pt(4000.0, 1500.0), pt(2000.0, 1500.0), l, 150.0),
            parede(a, pt(2000.0, 1500.0), pt(2000.0, 3000.0), l, 150.0),
            parede(a, pt(2000.0, 3000.0), pt(0.0, 3000.0), l, 150.0),
            parede(a, pt(0.0, 3000.0), pt(0.0, 0.0), l, 150.0),
        ];
        let rede = Rede::montar(com_ids(v));
        assert_eq!(rede.nos().len(), 6);
    }

    #[test]
    fn t_no_eixo_cria_no_na_parede_que_recebe() {
        let a = amb();
        let l = LadoReferencia::Centro;
        // Parede de 4 m no eixo X; divisória de (2000, 0) para cima, com a ponta exata no eixo.
        let v = vec![
            parede(a, pt(0.0, 0.0), pt(4000.0, 0.0), l, 150.0),
            parede(a, pt(2000.0, 0.0), pt(2000.0, 2000.0), l, 150.0),
        ];
        let rede = Rede::montar(com_ids(v));
        // Quatro nós: as pontas de 0 e 4000, o T em (2000, 0) (ponta da divisória sobre o eixo) e a
        // outra ponta da divisória, em (2000, 2000).
        assert_eq!(rede.nos().len(), 4);
        // A parede de 0 a 4000 é cortada em dois trechos pelo T.
        let da_base: Vec<&Trecho> = rede
            .trechos()
            .iter()
            .filter(|t| rede.parede(t.parede).unwrap().inicio == pt(0.0, 0.0))
            .collect();
        assert_eq!(da_base.len(), 2);
        assert!((da_base[0].s1 - 2000.0).abs() < 1e-9);
    }

    #[test]
    fn t_na_face_cria_no_na_projecao_no_eixo_e_guarda_a_ponta() {
        let a = amb();
        // Parede do lado esquerdo do eixo (Esquerdo): o corpo vai de -150 a 0 em Y. A face
        // de baixo fica em y = -150. A divisória termina em y = -149.5 (0,5 mm da face).
        let v = vec![
            parede(
                a,
                pt(0.0, 0.0),
                pt(4000.0, 0.0),
                LadoReferencia::Esquerdo,
                150.0,
            ),
            parede(
                a,
                pt(2000.0, -149.5),
                pt(2000.0, -2000.0),
                LadoReferencia::Centro,
                150.0,
            ),
        ];
        let rede = Rede::montar(com_ids(v));
        // O nó de T fica na projeção no eixo (2000, 0), não na ponta.
        let t = rede
            .nos()
            .iter()
            .find(|n| n.pontas.contains(&pt(2000.0, -149.5)))
            .expect("nó com a ponta da divisória");
        assert!((t.ponto.x - 2000.0).abs() < 1e-9 && t.ponto.y.abs() < 1e-9);
        assert_eq!(t.pontas[0], pt(2000.0, -149.5));
    }

    #[test]
    fn x_no_meio_cria_no_de_cruzamento() {
        let a = amb();
        let l = LadoReferencia::Centro;
        let v = vec![
            parede(a, pt(0.0, 2000.0), pt(4000.0, 2000.0), l, 150.0),
            parede(a, pt(2000.0, 0.0), pt(2000.0, 4000.0), l, 150.0),
        ];
        let rede = Rede::montar(com_ids(v));
        assert_eq!(rede.nos().len(), 5);
        assert!(rede.no_perto(pt(2000.0, 2000.0), 1e-6).is_some());
    }

    #[test]
    fn folga_de_meio_milimetro_ainda_e_o_mesmo_no() {
        let a = amb();
        let l = LadoReferencia::Centro;
        let v = vec![
            parede(a, pt(0.0, 0.0), pt(3000.0, 0.0), l, 150.0),
            parede(a, pt(3000.5, 0.0), pt(3000.5, 2000.0), l, 150.0),
        ];
        let rede = Rede::montar(com_ids(v));
        assert_eq!(
            rede.nos().len(),
            3,
            "as duas pontas perto se tornam um nó só"
        );
        // Folga de 2 mm não junta.
        let v2 = vec![
            parede(a, pt(0.0, 0.0), pt(3000.0, 0.0), l, 150.0),
            parede(a, pt(3002.0, 0.0), pt(3002.0, 2000.0), l, 150.0),
        ];
        let rede2 = Rede::montar(com_ids(v2));
        assert_eq!(rede2.nos().len(), 4);
    }

    #[test]
    fn dois_ambientes_no_mesmo_nivel_entram_na_mesma_rede() {
        let a1 = Id::de_uuid(modelo::Uuid::from_u128(1));
        let a2 = Id::de_uuid(modelo::Uuid::from_u128(2));
        let l = LadoReferencia::Centro;
        let v = vec![
            parede(a1, pt(0.0, 0.0), pt(3000.0, 0.0), l, 150.0),
            parede(a2, pt(3000.0, 0.0), pt(6000.0, 0.0), l, 150.0),
        ];
        let rede = Rede::montar(com_ids(v));
        assert_eq!(rede.paredes().len(), 2);
        assert_eq!(rede.nos().len(), 3);
    }

    #[test]
    fn do_nivel_separa_niveis_e_ignora_demolir() {
        let mut projeto = Projeto::novo("teste");
        let (nivel_a, nivel_b, amb_id) = (Id::novo(), Id::novo(), Id::novo());
        projeto
            .transacao("montar", |tx| {
                tx.inserir_com_id(
                    nivel_a,
                    Nivel {
                        nome: "A".into(),
                        elevacao: 0.0,
                        pe_direito: 2700.0,
                        ordem: 0,
                        etiquetas: vec![],
                    },
                )?;
                tx.inserir_com_id(
                    nivel_b,
                    Nivel {
                        nome: "B".into(),
                        elevacao: 3000.0,
                        pe_direito: 2700.0,
                        ordem: 1,
                        etiquetas: vec![],
                    },
                )?;
                tx.inserir_com_id(
                    amb_id,
                    modelo::Ambiente {
                        nome: "Sala".into(),
                        pe_direito: 2700.0,
                        ordem: 0,
                        nivel: Some(nivel_a),
                        etiquetas: vec![],
                        codigo: 0,
                    },
                )?;
                let base =
                    |a: PontoPlanta, b: PontoPlanta, fase: Fase, nivel: Option<Id<Nivel>>| Parede {
                        ambiente: amb_id,
                        nivel,
                        inicio: a,
                        fim: b,
                        espessura: 150.0,
                        altura: 2700.0,
                        lado_referencia: LadoReferencia::Centro,
                        fase,
                        etiquetas: vec![],
                        material_face_esquerda: None,
                        material_face_direita: None,
                    };
                tx.inserir(base(pt(0.0, 0.0), pt(3000.0, 0.0), Fase::Existente, None));
                tx.inserir(base(
                    pt(0.0, 0.0),
                    pt(0.0, 3000.0),
                    Fase::Existente,
                    Some(nivel_b),
                ));
                tx.inserir(base(
                    pt(3000.0, 0.0),
                    pt(3000.0, 3000.0),
                    Fase::Demolir,
                    None,
                ));
                Ok(())
            })
            .expect("transação de teste");
        let rede_a = Rede::do_nivel(&projeto, nivel_a);
        // Só a parede do nível A (a Demolir fica de fora, a do nível B também).
        assert_eq!(rede_a.paredes().len(), 1);
        let rede_b = Rede::do_nivel(&projeto, nivel_b);
        assert_eq!(rede_b.paredes().len(), 1);
    }

    #[test]
    fn parede_perto_escolhe_a_mais_perto_e_desempata_pelo_id() {
        let a = amb();
        let l = LadoReferencia::Centro;
        let v = vec![
            parede(a, pt(0.0, 0.0), pt(4000.0, 0.0), l, 150.0),
            parede(a, pt(0.0, 0.0), pt(4000.0, 0.0), l, 150.0),
        ];
        let rede = Rede::montar(com_ids(v));
        let (id, s, proj) = rede.parede_perto(pt(1000.0, 0.3), 1.0).expect("perto");
        assert_eq!(id, rede.paredes()[0].id, "empate exato: o menor Id");
        assert!((s - 1000.0).abs() < 1e-9 && (proj.x - 1000.0).abs() < 1e-9);
        // Medida ao corpo (Centro: 75 mm para cada lado do eixo): 80 mm do eixo são 5 mm fora do corpo.
        assert!(rede.parede_perto(pt(1000.0, 5.0), 1.0).is_some());
        assert!(rede.parede_perto(pt(1000.0, 80.0), 1.0).is_none());
    }

    #[test]
    fn parede_perto_mede_ao_corpo_e_nao_ao_eixo() {
        // Parede y = 3000, corpo de 3000 a 3150 (lado Direito, espessura 150), encaixe de 100 mm.
        let a = amb();
        let v = vec![parede(
            a,
            pt(0.0, 3000.0),
            pt(4000.0, 3000.0),
            LadoReferencia::Direito,
            150.0,
        )];
        let rede = Rede::montar(com_ids(v));
        assert!(rede.parede_perto(pt(1000.0, 3150.0), 100.0).is_some());
        assert!(rede.parede_perto(pt(1000.0, 3240.0), 100.0).is_some());
        assert!(rede.parede_perto(pt(1000.0, 3260.0), 100.0).is_none());
    }

    #[test]
    fn parede_perto_desempata_pelo_eixo_depois_pelo_id() {
        // Duas paredes encostadas no mesmo ponto pelo corpo: a de eixo mais perto ganha.
        let a = amb();
        let v = vec![
            parede(
                a,
                pt(0.0, 0.0),
                pt(4000.0, 0.0),
                LadoReferencia::Esquerdo,
                150.0,
            ),
            parede(
                a,
                pt(0.0, 100.0),
                pt(4000.0, 100.0),
                LadoReferencia::Direito,
                150.0,
            ),
        ];
        let rede = Rede::montar(com_ids(v));
        // (1000, 40): fora do corpo da segunda (corpo de 100 a 250, 60 mm) e dentro da primeira
        // (corpo de -150 a 0, a 40 mm do eixo): a primeira ganha pelo corpo.
        let (id, _, _) = rede.parede_perto(pt(1000.0, 40.0), 60.0).unwrap();
        assert_eq!(id, rede.paredes()[0].id);
    }

    #[test]
    fn parede_perto_empate_de_corpo_fica_com_o_eixo_mais_perto() {
        // Duas paredes com o ponto dentro do corpo das duas (corpo de -75 a 75 e de -55 a 95): o
        // eixo mais perto ganha, mesmo a de Id maior.
        let a = amb();
        let v = vec![
            parede(
                a,
                pt(0.0, 0.0),
                pt(4000.0, 0.0),
                LadoReferencia::Centro,
                150.0,
            ),
            parede(
                a,
                pt(0.0, 20.0),
                pt(4000.0, 20.0),
                LadoReferencia::Centro,
                150.0,
            ),
        ];
        let rede = Rede::montar(com_ids(v));
        let (id, _, _) = rede.parede_perto(pt(1000.0, 60.0), 1.0).unwrap();
        assert_eq!(id, rede.paredes()[1].id, "eixo a 40 mm ganha do de 60 mm");
    }

    #[test]
    fn direcao_dominante_soma_comprimentos_e_trata_a_volta_de_90_graus() {
        let a = amb();
        let g = |graus: f64| {
            let r = graus.to_radians();
            pt(1000.0 * r.cos(), 1000.0 * r.sin())
        };
        // 89,999° e 0,001° são o mesmo grupo (módulo 90°): somam 2000 mm, contra 1500 mm a 30°.
        let v = vec![
            parede(a, pt(0.0, 0.0), g(89.999), LadoReferencia::Centro, 150.0),
            parede(a, pt(0.0, 0.0), g(0.001), LadoReferencia::Centro, 150.0),
            parede(a, pt(0.0, 0.0), g(30.0), LadoReferencia::Centro, 1500.0),
        ];
        let rede = Rede::montar(com_ids(v));
        let (dx, dy) = rede.direcao_dominante().unwrap();
        // O grupo ganhador é o de 0/90°: direção exatamente X ou Y.
        assert!(
            dx == 1.0 && dy == 0.0 || dx == 0.0 && dy == 1.0,
            "{dx} {dy}"
        );
    }

    #[test]
    fn direcao_dominante_empate_fica_com_a_mais_perto_de_x() {
        let a = amb();
        let g = |graus: f64| {
            let r = graus.to_radians();
            pt(1000.0 * r.cos(), 1000.0 * r.sin())
        };
        // 20° e 70° (módulo 90°, o mesmo grupo de 20° e de -20°...) somam o mesmo: vence o de 20°.
        let v = vec![
            parede(a, pt(0.0, 0.0), g(70.0), LadoReferencia::Centro, 1000.0),
            parede(a, pt(0.0, 0.0), g(20.0), LadoReferencia::Centro, 1000.0),
        ];
        let rede = Rede::montar(com_ids(v));
        let (dx, dy) = rede.direcao_dominante().unwrap();
        assert!(
            (dy.atan2(dx).to_degrees() - 20.0).abs() < 1e-9
                || (dy.atan2(dx).to_degrees() - 70.0).abs() < 1e-9
        );
    }

    #[test]
    fn direcao_dominante_de_rede_vazia_e_none() {
        assert!(Rede::default().direcao_dominante().is_none());
    }
}
