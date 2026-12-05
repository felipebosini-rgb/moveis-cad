//! Seleção de entidades na tela: por clique, por janela e por cruzamento.
//!
//! Trabalha sobre as primitivas da [`exibicao`](crate::exibicao): cada [`Primitiva`] sabe a
//! entidade de topo de onde veio (`origem`), e a seleção agrupa por ela. O conteúdo de janela do
//! papel (`origem == None`) nunca é selecionado. **Selecionar nunca muda o documento**: este
//! módulo só lê o documento (para saber a camada de cada entidade) e a exibição.
//!
//! Vem de `cad.selecao.pas` e da parte de seleção de `cad.edicao.pas` do programa original (que
//! seguiu o AutoCAD 2020: `ssget "_W"` e `"_C"`, medidos em `tests/dxf/autocad-2020-cad20-*` e
//! `cad21`), mais os casos S1 a S5 da especificação de comportamento.
//!
//! # As peças
//!
//! - [`Cenario`]: o que se pode escolher agora. Junta a [`Exibicao`] montada com as camadas do
//!   documento (travada, desligada, congelada) e responde as perguntas geométricas: a entidade
//!   perto de um ponto ([`Cenario::achar_entidade`]), as da caixa de mira
//!   ([`Cenario::candidatas_na_mira`]), as da janela ou do cruzamento
//!   ([`Cenario::entidades_na_janela`], [`Cenario::entidades_no_arrasto`]) e tudo
//!   ([`Cenario::selecionar_tudo`]). Monte um por exibição; ele não segura o documento.
//! - [`Selecao`]: o estado da seleção. Guarda só `Id`s (a ordem em que entraram, um conjunto para
//!   consulta rápida e o ciclo dos cliques repetidos), sem referência ao documento. Uma entidade
//!   que deixou de existir sai por [`Selecao::filtrar`].
//! - Funções de geometria sobre uma primitiva: [`primitiva_dentro`], [`primitiva_cruza`],
//!   [`caixa_da_primitiva`] e [`distancia_da_primitiva`].
//!
//! # Regras
//!
//! - **Janela** (arrasto para a direita): a entidade entra se tem ao menos uma primitiva e **todas**
//!   estão inteiras dentro do retângulo (S1: a linha que cruza o retângulo não entra).
//!   **Cruzamento** (arrasto para a esquerda): entra se **alguma** primitiva toca o retângulo ou
//!   está dentro dele (S2). O sentido é o do eixo X: o canto final à esquerda do inicial é
//!   cruzamento ([`e_cruzada`]); na vertical é janela.
//! - **Camadas**: a regra vale para a camada da **própria entidade de topo** (a inserção, a cota,
//!   a linha), e não para o que há dentro do bloco. A exibição já não desenha a camada congelada,
//!   nem a desligada (menos inserção, cota e janela, que atravessam a camada desligada); então o
//!   que não se vê não se escolhe. Ainda: **camada travada não seleciona** por clique, por mira,
//!   por janela nem por "selecionar tudo" (S4), mas continua visível e **com captura de pontos**
//!   ([`Cenario::achar_para_captura`] é o gancho para a etapa 5); e "selecionar tudo" também deixa
//!   de fora a entidade cuja camada está desligada ou congelada, mesmo a que a exibição desenha
//!   (S3).
//! - **Clique**: [`Cenario::achar_entidade`] escolhe a entidade de topo mais perto do ponto, até a
//!   tolerância (empate: a de cima, pintada por último). [`Selecao::clicar_na_mira`] usa uma caixa
//!   de mira em volta do ponto (texto pela área da caixa, com a descida das letras `g j p q y`),
//!   soma a de cima; o clique repetido no mesmo ponto troca pela de baixo, até voltar à de cima;
//!   Shift tira (S5: selecionar A e Shift+clique em A deixa a seleção vazia).
//!
//! # Texto
//!
//! O AutoCAD testa os traços das letras. Aqui só há a caixa do texto. Na cruzada, o retângulo todo
//! dentro da caixa só seleciona se o lado maior dele tem pelo menos [`LADO_QUE_ACHA_TRACO`] da
//! altura da caixa (limiar nosso, não medido; ver `cad.selecao.pas`). Na mira, o texto conta pela
//! área da caixa.

use std::collections::{HashMap, HashSet};

use modelo::{Documento2D, Entidade2D, Id, Ponto2D};

use crate::exibicao::mtexto::TextoDesenhado;
use crate::exibicao::{Exibicao, FormaPrimitiva, Primitiva};
use crate::indice::IndiceEntidades;

/// Tolerância relativa da borda do retângulo (1e-9 da maior coordenada, no mínimo 1e-9). Medido no
/// AutoCAD: na borda exata seleciona; meio pixel para dentro da borda já não.
pub const TOLERANCIA_BORDA: f64 = 1e-9;

/// Cruzada dentro da caixa do texto: lado mínimo do retângulo, em alturas da caixa, que conta como
/// traço de letra. Escolha nossa (não medida).
pub const LADO_QUE_ACHA_TRACO: f64 = 0.4;

/// Quanto a perna de `g j p q y` desce abaixo da linha de base, em alturas do texto.
pub const DESCE_DA_LETRA: f64 = 0.3;

/// Acima disso, as entidades selecionadas não mostram alças (`GRIPOBJLIMIT` do AutoCAD, padrão
/// 100). As alças são da parte B da etapa 3; a constante fica aqui porque é da seleção.
pub const LIMITE_ENTIDADES_COM_ALCAS: usize = 100;

// ---------------------------------------------------------------------------------------
// Geometria
// ---------------------------------------------------------------------------------------

/// Retângulo normalizado, com a tolerância da borda já somada.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RetanguloSelecao {
    pub x_min: f64,
    pub y_min: f64,
    pub x_max: f64,
    pub y_max: f64,
}

impl RetanguloSelecao {
    /// O retângulo dos cantos `p1` e `p2` (em qualquer ordem), com a tolerância da borda.
    pub fn de(p1: Ponto2D, p2: Ponto2D) -> Self {
        // `f64::min` e `max` ignoram o NaN: um canto que não é número não pode virar um
        // retângulo que parece bom. Retângulo de NaN não contém nada.
        if !(p1.x.is_finite() && p1.y.is_finite() && p2.x.is_finite() && p2.y.is_finite()) {
            return RetanguloSelecao {
                x_min: f64::NAN,
                y_min: f64::NAN,
                x_max: f64::NAN,
                y_max: f64::NAN,
            };
        }
        let x_min = p1.x.min(p2.x);
        let x_max = p1.x.max(p2.x);
        let y_min = p1.y.min(p2.y);
        let y_max = p1.y.max(p2.y);
        let maior = x_min
            .abs()
            .max(x_max.abs())
            .max(y_min.abs().max(y_max.abs()));
        let tol = TOLERANCIA_BORDA * maior.max(1.0);
        RetanguloSelecao {
            x_min: x_min - tol,
            y_min: y_min - tol,
            x_max: x_max + tol,
            y_max: y_max + tol,
        }
    }

    /// O ponto está no retângulo (borda inclusive)?
    pub fn contem(&self, p: Ponto2D) -> bool {
        p.x >= self.x_min && p.x <= self.x_max && p.y >= self.y_min && p.y <= self.y_max
    }

    fn finito(&self) -> bool {
        self.x_min.is_finite()
            && self.y_min.is_finite()
            && self.x_max.is_finite()
            && self.y_max.is_finite()
    }
}

/// O canto final está à esquerda do inicial? (AutoCAD: da direita para a esquerda é cruzamento.)
pub fn e_cruzada(inicio: Ponto2D, fim: Ponto2D) -> bool {
    fim.x < inicio.x
}

fn pt(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

/// A caixa de um trecho de texto: o que a seleção usa dele (sem o texto em si).
#[derive(Clone, Copy, Debug)]
struct CaixaDeTexto {
    base: Ponto2D,
    altura: f64,
    largura: f64,
    rotacao: f64,
    espelhado: bool,
}

impl CaixaDeTexto {
    fn de(t: &TextoDesenhado) -> Self {
        CaixaDeTexto {
            base: t.base,
            altura: t.altura,
            largura: t.largura,
            rotacao: t.rotacao,
            espelhado: t.espelhado,
        }
    }

    /// Os quatro cantos: base esquerda, base direita, topo direito, topo esquerdo (a mesma conta
    /// de [`TextoDesenhado::cantos`]).
    fn cantos(&self) -> [Ponto2D; 4] {
        let (si, co) = self.rotacao.to_radians().sin_cos();
        let cima = if self.espelhado { -1.0 } else { 1.0 };
        let c0 = self.base;
        let c1 = pt(c0.x + co * self.largura, c0.y + si * self.largura);
        let c2 = pt(
            c1.x - si * cima * self.altura,
            c1.y + co * cima * self.altura,
        );
        let c3 = pt(
            c0.x - si * cima * self.altura,
            c0.y + co * cima * self.altura,
        );
        [c0, c1, c2, c3]
    }

    /// Desce a caixa até a perna das letras (`g j p q y`): a base sai [`DESCE_DA_LETRA`] da
    /// altura para baixo e a altura passa a 1,3 da original.
    fn descida(&self) -> Self {
        let mut desce = DESCE_DA_LETRA * self.altura;
        if self.espelhado {
            desce = -desce;
        }
        let (si, co) = self.rotacao.to_radians().sin_cos();
        CaixaDeTexto {
            base: pt(self.base.x + si * desce, self.base.y - co * desce),
            altura: self.altura * (1.0 + DESCE_DA_LETRA),
            ..*self
        }
    }
}

fn tem_perna(texto: &str) -> bool {
    texto
        .chars()
        .any(|c| matches!(c, 'g' | 'j' | 'p' | 'q' | 'y'))
}

/// Os anéis de um polígono: `inicio_aneis` diz onde começa cada um (vazio: um anel só). Índices
/// fora do limite não dão pânico: o anel é cortado ao que existe.
fn aneis<'a>(
    pontos: &'a [Ponto2D],
    inicio_aneis: &'a [usize],
) -> impl Iterator<Item = &'a [Ponto2D]> + 'a {
    let n = inicio_aneis.len().max(1);
    (0..n).map(move |k| {
        let ini = inicio_aneis.get(k).copied().unwrap_or(0).min(pontos.len());
        let fim = inicio_aneis
            .get(k + 1)
            .copied()
            .unwrap_or(pontos.len())
            .clamp(ini, pontos.len());
        &pontos[ini..fim]
    })
}

/// O ponto está dentro de um número ímpar de anéis (regra par-ímpar sobre todos)?
fn dentro_dos_aneis(pontos: &[Ponto2D], inicio_aneis: &[usize], q: Ponto2D) -> bool {
    let mut dentro = false;
    for anel in aneis(pontos, inicio_aneis) {
        if anel.len() < 3 {
            continue;
        }
        let mut j = anel.len() - 1;
        for i in 0..anel.len() {
            let (a, b) = (anel[i], anel[j]);
            if ((a.y > q.y) != (b.y > q.y)) && (q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x)
            {
                dentro = !dentro;
            }
            j = i;
        }
    }
    dentro
}

/// O segmento A-B encosta no retângulo (que já tem a tolerância)? Recorte de Liang-Barsky. Segmento
/// de comprimento zero: o ponto dentro.
fn segmento_cruza(a: Ponto2D, b: Ponto2D, r: &RetanguloSelecao) -> bool {
    if r.contem(a) || r.contem(b) {
        return true;
    }
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    if dx == 0.0 && dy == 0.0 {
        return false;
    }
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    let mut cortar = |p: f64, q: f64| -> bool {
        if p == 0.0 {
            return q >= 0.0;
        }
        let t = q / p;
        if p < 0.0 {
            if t > t1 {
                return false;
            }
            if t > t0 {
                t0 = t;
            }
        } else {
            if t < t0 {
                return false;
            }
            if t < t1 {
                t1 = t;
            }
        }
        true
    };
    let ok = cortar(-dx, a.x - r.x_min)
        && cortar(dx, r.x_max - a.x)
        && cortar(-dy, a.y - r.y_min)
        && cortar(dy, r.y_max - a.y);
    ok && t0 <= t1
}

/// Um arco ou círculo, como a seleção o vê.
#[derive(Clone, Copy)]
struct ArcoSel {
    centro: Ponto2D,
    raio: f64,
    inicio: f64,
    fim: f64,
    circulo: bool,
}

impl ArcoSel {
    /// Varredura em graus (0 < v <= 360).
    fn varredura(&self) -> f64 {
        if self.circulo {
            return 360.0;
        }
        let v = self.fim - self.inicio;
        if v <= 0.0 { v + 360.0 } else { v }
    }

    /// O ângulo (graus) está na varredura do arco? Tolerância pequena nas pontas.
    fn contem_angulo(&self, ang: f64) -> bool {
        const EPS: f64 = 1e-9;
        if self.circulo {
            return true;
        }
        let rel = ang - self.inicio;
        let rel = rel - 360.0 * (rel / 360.0).floor();
        rel <= self.varredura() + EPS || rel >= 360.0 - EPS
    }

    fn ponto(&self, graus: f64) -> Ponto2D {
        let (s, c) = graus.to_radians().sin_cos();
        pt(self.centro.x + self.raio * c, self.centro.y + self.raio * s)
    }

    fn dentro(&self, r: &RetanguloSelecao) -> bool {
        if self.circulo || self.raio <= 0.0 {
            return self.centro.x - self.raio >= r.x_min
                && self.centro.x + self.raio <= r.x_max
                && self.centro.y - self.raio >= r.y_min
                && self.centro.y + self.raio <= r.y_max;
        }
        if !r.contem(self.ponto(self.inicio))
            || !r.contem(self.ponto(self.inicio + self.varredura()))
        {
            return false;
        }
        // Quadrantes (0, 90, 180, 270) que caem na varredura.
        (0..4).all(|q| {
            let ang = f64::from(q) * 90.0;
            !self.contem_angulo(ang) || r.contem(self.ponto(ang))
        })
    }

    /// Corta a reta horizontal `y = y0` entre `x_min` e `x_max` num ângulo do arco?
    fn corta_horizontal(&self, y0: f64, r: &RetanguloSelecao) -> bool {
        let dy = y0 - self.centro.y;
        if dy.abs() > self.raio {
            return false;
        }
        let dx = (self.raio * self.raio - dy * dy).max(0.0).sqrt();
        [-1.0, 1.0].iter().any(|s| {
            let x = self.centro.x + s * dx;
            x >= r.x_min && x <= r.x_max && self.contem_angulo((dy).atan2(s * dx).to_degrees())
        })
    }

    fn corta_vertical(&self, x0: f64, r: &RetanguloSelecao) -> bool {
        let dx = x0 - self.centro.x;
        if dx.abs() > self.raio {
            return false;
        }
        let dy = (self.raio * self.raio - dx * dx).max(0.0).sqrt();
        [-1.0, 1.0].iter().any(|s| {
            let y = self.centro.y + s * dy;
            y >= r.y_min && y <= r.y_max && self.contem_angulo((s * dy).atan2(dx).to_degrees())
        })
    }

    fn cruza(&self, r: &RetanguloSelecao) -> bool {
        if self.raio <= 0.0 {
            return r.contem(self.centro);
        }
        if self.circulo {
            if self.dentro(r) {
                return true;
            }
        } else if r.contem(self.ponto(self.inicio))
            || r.contem(self.ponto(self.inicio + self.varredura()))
        {
            return true;
        }
        self.corta_horizontal(r.y_min, r)
            || self.corta_horizontal(r.y_max, r)
            || self.corta_vertical(r.x_min, r)
            || self.corta_vertical(r.x_max, r)
    }

    /// Caixa real do arco (pontas e quadrantes da varredura).
    fn caixa(&self) -> (Ponto2D, Ponto2D) {
        if self.circulo || self.raio <= 0.0 {
            return (
                pt(self.centro.x - self.raio, self.centro.y - self.raio),
                pt(self.centro.x + self.raio, self.centro.y + self.raio),
            );
        }
        let mut pontos = vec![
            self.ponto(self.inicio),
            self.ponto(self.inicio + self.varredura()),
        ];
        for q in 0..4 {
            let ang = f64::from(q) * 90.0;
            if self.contem_angulo(ang) {
                pontos.push(self.ponto(ang));
            }
        }
        caixa_de_pontos(&pontos).unwrap_or((self.centro, self.centro))
    }
}

fn caixa_de_pontos(pontos: &[Ponto2D]) -> Option<(Ponto2D, Ponto2D)> {
    let primeiro = *pontos.first()?;
    let (mut mn, mut mx) = (primeiro, primeiro);
    for p in &pontos[1..] {
        mn.x = mn.x.min(p.x);
        mn.y = mn.y.min(p.y);
        mx.x = mx.x.max(p.x);
        mx.y = mx.y.max(p.y);
    }
    Some((mn, mx))
}

fn arco_de(forma: &FormaPrimitiva) -> Option<ArcoSel> {
    match forma {
        FormaPrimitiva::Arco {
            centro,
            raio,
            angulo_inicio,
            angulo_fim,
            circulo,
        } => Some(ArcoSel {
            centro: *centro,
            raio: *raio,
            inicio: *angulo_inicio,
            fim: *angulo_fim,
            circulo: *circulo,
        }),
        _ => None,
    }
}

/// O polígono (todos os anéis) encosta no retângulo ou o contém?
fn poligono_cruza(pontos: &[Ponto2D], inicio_aneis: &[usize], r: &RetanguloSelecao) -> bool {
    if pontos.is_empty() {
        return false;
    }
    for anel in aneis(pontos, inicio_aneis) {
        let Some(&ultimo) = anel.last() else {
            continue;
        };
        let mut anterior = ultimo;
        for &p in anel {
            if segmento_cruza(anterior, p, r) {
                return true;
            }
            anterior = p;
        }
    }
    // Nenhuma aresta encosta: o retângulo está todo dentro ou todo fora da área; basta um canto.
    dentro_dos_aneis(pontos, inicio_aneis, pt(r.x_min, r.y_min))
}

/// Em que contexto o texto é testado: na janela e no cruzamento ele desce a caixa só se tem letra
/// com perna; na mira sempre desce, e o retângulo dentro da caixa seleciona pela área.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Contexto {
    Janela,
    Mira,
}

fn caixa_do_texto_no(t: &TextoDesenhado, contexto: Contexto) -> CaixaDeTexto {
    let caixa = CaixaDeTexto::de(t);
    if contexto == Contexto::Mira || tem_perna(&t.texto) {
        caixa.descida()
    } else {
        caixa
    }
}

/// A forma está inteiramente dentro do retângulo?
fn forma_dentro(forma: &FormaPrimitiva, r: &RetanguloSelecao) -> bool {
    match forma {
        FormaPrimitiva::Segmento { a, b } => r.contem(*a) && r.contem(*b),
        FormaPrimitiva::Arco { .. } => arco_de(forma).is_some_and(|a| a.dentro(r)),
        FormaPrimitiva::Poligono { pontos, .. } => {
            !pontos.is_empty() && pontos.iter().all(|p| r.contem(*p))
        }
        FormaPrimitiva::Texto(t) => CaixaDeTexto::de(t).cantos().iter().all(|c| r.contem(*c)),
    }
}

/// O teste exato do cruzamento (a caixa envolvente já foi vista).
fn forma_cruza_exato(forma: &FormaPrimitiva, r: &RetanguloSelecao, contexto: Contexto) -> bool {
    match forma {
        FormaPrimitiva::Segmento { a, b } => segmento_cruza(*a, *b, r),
        FormaPrimitiva::Arco { .. } => arco_de(forma).is_some_and(|a| a.cruza(r)),
        FormaPrimitiva::Poligono {
            pontos,
            inicio_aneis,
        } => poligono_cruza(pontos, inicio_aneis, r),
        FormaPrimitiva::Texto(t) => {
            // O contorno da caixa (caixa toda dentro: as pontas dos lados estão dentro, também
            // entra) ou o retângulo grande o bastante dentro dela (ver o módulo).
            let caixa = caixa_do_texto_no(t, contexto);
            let [c0, c1, c2, c3] = caixa.cantos();
            if segmento_cruza(c0, c1, r)
                || segmento_cruza(c1, c2, r)
                || segmento_cruza(c2, c3, r)
                || segmento_cruza(c3, c0, r)
            {
                return true;
            }
            let lado = (r.x_max - r.x_min).max(r.y_max - r.y_min);
            if contexto == Contexto::Mira || lado >= LADO_QUE_ACHA_TRACO * caixa.altura {
                return dentro_dos_aneis(&[c0, c1, c2, c3], &[], pt(r.x_min, r.y_min));
            }
            false
        }
    }
}

/// Caixa envolvente da forma no contexto (o texto com a caixa já descida, se for o caso).
fn caixa_da_forma(forma: &FormaPrimitiva, contexto: Contexto) -> Option<(Ponto2D, Ponto2D)> {
    match forma {
        FormaPrimitiva::Segmento { a, b } => caixa_de_pontos(&[*a, *b]),
        FormaPrimitiva::Poligono { pontos, .. } => caixa_de_pontos(pontos),
        FormaPrimitiva::Texto(t) => caixa_de_pontos(&caixa_do_texto_no(t, contexto).cantos()),
        FormaPrimitiva::Arco { .. } => arco_de(forma).map(|a| a.caixa()),
    }
}

/// Filtro pela caixa envolvente e, se não decide, o teste exato.
fn forma_cruza(forma: &FormaPrimitiva, r: &RetanguloSelecao, contexto: Contexto) -> bool {
    let Some((mn, mx)) = caixa_da_forma(forma, contexto) else {
        return false;
    };
    if mx.x < r.x_min || mn.x > r.x_max || mx.y < r.y_min || mn.y > r.y_max {
        return false;
    }
    if mn.x >= r.x_min && mx.x <= r.x_max && mn.y >= r.y_min && mx.y <= r.y_max {
        return true;
    }
    forma_cruza_exato(forma, r, contexto)
}

/// A primitiva está inteiramente dentro do retângulo?
pub fn primitiva_dentro(p: &Primitiva, r: &RetanguloSelecao) -> bool {
    forma_dentro(&p.forma, r)
}

/// A primitiva encosta no retângulo ou está dentro dele? (Teste da cruzada; o texto pela caixa
/// que desce até a perna das letras se tem `g j p q y`.)
pub fn primitiva_cruza(p: &Primitiva, r: &RetanguloSelecao) -> bool {
    forma_cruza(&p.forma, r, Contexto::Janela)
}

/// Caixa envolvente da primitiva (arco: a real, com os quadrantes). `None` se não tem pontos.
pub fn caixa_da_primitiva(p: &Primitiva) -> Option<(Ponto2D, Ponto2D)> {
    caixa_da_forma(&p.forma, Contexto::Janela)
}

fn distancia_ao_segmento(q: Ponto2D, a: Ponto2D, b: Ponto2D) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let l2 = dx * dx + dy * dy;
    if l2 <= 0.0 {
        return (q.x - a.x).hypot(q.y - a.y);
    }
    let t = (((q.x - a.x) * dx + (q.y - a.y) * dy) / l2).clamp(0.0, 1.0);
    (q.x - (a.x + t * dx)).hypot(q.y - (a.y + t * dy))
}

/// Distância de `q` à primitiva, em unidades do desenho. No polígono cheio (hachura, sólido),
/// o ponto dentro dele vale `dentro_do_cheio` (quando é menor que a distância à borda).
pub fn distancia_da_primitiva(p: &Primitiva, q: Ponto2D, dentro_do_cheio: f64) -> f64 {
    match &p.forma {
        FormaPrimitiva::Segmento { a, b } => distancia_ao_segmento(q, *a, *b),
        FormaPrimitiva::Arco { .. } => {
            let Some(a) = arco_de(&p.forma) else {
                return 1e300;
            };
            let d = (q.x - a.centro.x).hypot(q.y - a.centro.y);
            if a.circulo {
                return (d - a.raio).abs();
            }
            let ang = (q.y - a.centro.y).atan2(q.x - a.centro.x).to_degrees();
            let mut varre = a.fim - a.inicio;
            if varre <= 0.0 {
                varre += 360.0;
            }
            let rel = ang - a.inicio;
            let rel = rel - 360.0 * (rel / 360.0).floor();
            if rel <= varre {
                (d - a.raio).abs()
            } else {
                let p0 = a.ponto(a.inicio);
                let p1 = a.ponto(a.fim);
                (q.x - p0.x)
                    .hypot(q.y - p0.y)
                    .min((q.x - p1.x).hypot(q.y - p1.y))
            }
        }
        FormaPrimitiva::Poligono {
            pontos,
            inicio_aneis,
        } => {
            if pontos.is_empty() {
                return 1e300;
            }
            let mut r = 1e300_f64;
            for anel in aneis(pontos, inicio_aneis) {
                let Some(&ultimo) = anel.last() else {
                    continue;
                };
                let mut anterior = ultimo;
                for &ponto in anel {
                    r = r.min(distancia_ao_segmento(q, anterior, ponto));
                    anterior = ponto;
                }
            }
            if pontos.len() >= 3 && dentro_dos_aneis(pontos, inicio_aneis, q) {
                r = r.min(dentro_do_cheio);
            }
            r
        }
        FormaPrimitiva::Texto(t) => {
            // A caixa do trecho: da base (um pouco abaixo, pela descida das letras) até a altura.
            let (si, co) = t.rotacao.to_radians().sin_cos();
            let cima = if t.espelhado { -1.0 } else { 1.0 };
            let s = (q.x - t.base.x) * co + (q.y - t.base.y) * si;
            let h = ((q.x - t.base.x) * -si + (q.y - t.base.y) * co) * cima;
            let baixo = -DESCE_DA_LETRA * t.altura;
            (-s).max(s - t.largura)
                .max(0.0)
                .hypot((baixo - h).max(h - t.altura).max(0.0))
        }
    }
}

// ---------------------------------------------------------------------------------------
// Cenário: o que se pode escolher na exibição
// ---------------------------------------------------------------------------------------

/// Estado de cada camada que não é "ligada, livre e descongelada": nome em minúsculas (a mesma
/// comparação de `mesmo_nome`) → (travada, desligada ou congelada).
fn estados_das_camadas(documento: &Documento2D) -> HashMap<String, (bool, bool)> {
    documento
        .camadas
        .iter()
        .filter(|c| c.travada || !c.ligada || c.congelada)
        .map(|c| (c.nome.to_lowercase(), (c.travada, !c.ligada || c.congelada)))
        .collect()
}

/// A exibição montada e o que o documento diz sobre as camadas das entidades dela. Responde onde
/// está cada entidade e quais entram numa janela; não segura o documento (monte de novo quando
/// a exibição for refeita ou a camada de alguém mudar).
#[derive(Clone, Debug)]
pub struct Cenario<'a> {
    exib: &'a Exibicao,
    /// Entidades de topo da exibição cuja camada própria está travada: visíveis e com captura de
    /// pontos, mas não se escolhem.
    travadas: HashSet<Id<Entidade2D>>,
    /// Entidades de topo cuja camada própria está desligada ou congelada (a exibição desenha
    /// algumas, como a inserção): ficam fora de "selecionar tudo".
    desligadas: HashSet<Id<Entidade2D>>,
}

impl<'a> Cenario<'a> {
    /// O cenário da exibição, com as camadas do documento do qual ela foi montada. Monta um
    /// [`IndiceEntidades`] por dentro; quem já tem um usa [`Cenario::com_indice`].
    pub fn novo(documento: &Documento2D, exib: &'a Exibicao) -> Self {
        // Sem camada travada, desligada ou congelada não há o que procurar: nem monta o índice.
        if estados_das_camadas(documento).is_empty() {
            return Self::sem_camadas(exib);
        }
        Self::com_indice(documento, &IndiceEntidades::novo(documento), exib)
    }

    /// Como [`Cenario::novo`], com o índice do documento já montado.
    pub fn com_indice(
        documento: &Documento2D,
        indice: &IndiceEntidades,
        exib: &'a Exibicao,
    ) -> Self {
        let estados = estados_das_camadas(documento);
        let mut travadas = HashSet::new();
        let mut desligadas = HashSet::new();
        if !estados.is_empty() {
            let mut vistas: HashSet<Id<Entidade2D>> = HashSet::new();
            for p in &exib.primitivas {
                let Some(id) = p.origem else { continue };
                if !vistas.insert(id) {
                    continue;
                }
                let Some(e) = indice.entidade(documento, id) else {
                    continue;
                };
                if let Some(&(travada, desligada)) = estados.get(&e.comuns.camada.to_lowercase()) {
                    if travada {
                        travadas.insert(id);
                    }
                    if desligada {
                        desligadas.insert(id);
                    }
                }
            }
        }
        Cenario {
            exib,
            travadas,
            desligadas,
        }
    }

    /// Cenário sem camadas: nenhuma entidade é travada nem desligada (só a geometria).
    pub fn sem_camadas(exib: &'a Exibicao) -> Self {
        Cenario {
            exib,
            travadas: HashSet::new(),
            desligadas: HashSet::new(),
        }
    }

    /// A exibição do cenário.
    pub fn exibicao(&self) -> &'a Exibicao {
        self.exib
    }

    /// A entidade é de camada travada (visível e com captura, mas não se escolhe)?
    pub fn travada(&self, id: Id<Entidade2D>) -> bool {
        self.travadas.contains(&id)
    }

    /// As entidades de camada travada que a exibição mostra.
    pub fn entidades_travadas(&self) -> impl Iterator<Item = Id<Entidade2D>> + '_ {
        self.travadas.iter().copied()
    }

    /// Pode ser escolhida (por clique, mira ou janela)?
    fn escolhivel(&self, id: Id<Entidade2D>) -> bool {
        self.travadas.is_empty() || !self.travadas.contains(&id)
    }

    /// A entidade de topo mais perto de `p` (no máximo `tol`, unidades do desenho) na lista
    /// mostrada; `None` se nenhuma. Não muda seleção nenhuma. Empate: a de cima (pintada
    /// depois). Dentro de área cheia conta quase como a tolerância (`0,99 * tol`): linha e texto
    /// perto ganham dela. A entidade de camada travada não conta.
    pub fn achar_entidade(&self, p: Ponto2D, tol: f64) -> Option<Id<Entidade2D>> {
        self.achar(p, tol, false)
    }

    /// Como [`Cenario::achar_entidade`], mas **vendo também as camadas travadas**: é o que a
    /// captura de pontos da etapa 5 precisa (a entidade travada não seleciona, mas os pontos dela
    /// capturam; S4). Aqui só se acha a entidade; a captura em si é da etapa 5.
    pub fn achar_para_captura(&self, p: Ponto2D, tol: f64) -> Option<Id<Entidade2D>> {
        self.achar(p, tol, true)
    }

    fn achar(&self, p: Ponto2D, tol: f64, com_travadas: bool) -> Option<Id<Entidade2D>> {
        if !(p.x.is_finite() && p.y.is_finite() && tol.is_finite()) {
            return None;
        }
        let mut resultado = None;
        let mut melhor = tol;
        for pr in &self.exib.primitivas {
            let Some(id) = pr.origem else { continue };
            if !com_travadas && !self.escolhivel(id) {
                continue;
            }
            let d = distancia_da_primitiva(pr, p, 0.99 * tol);
            // Empate: a de cima (pintada depois).
            if d <= melhor {
                melhor = d;
                resultado = Some(id);
            }
        }
        resultado
    }

    /// As entidades que caem na caixa de mira de meio lado `meio_lado` em volta de `p`, da de
    /// cima (pintada por último) para a de baixo, sem repetição. Teste do cruzamento; o texto
    /// conta pela área da caixa, que desce até a perna das letras.
    pub fn candidatas_na_mira(&self, p: Ponto2D, meio_lado: f64) -> Vec<Id<Entidade2D>> {
        if !(p.x.is_finite() && p.y.is_finite() && meio_lado.is_finite()) {
            return Vec::new();
        }
        let r = RetanguloSelecao::de(
            pt(p.x - meio_lado, p.y - meio_lado),
            pt(p.x + meio_lado, p.y + meio_lado),
        );
        let mut vistas: HashSet<Id<Entidade2D>> = HashSet::new();
        let mut resultado = Vec::new();
        for pr in self.exib.primitivas.iter().rev() {
            let Some(id) = pr.origem else { continue };
            if vistas.contains(&id) || !self.escolhivel(id) {
                continue;
            }
            if forma_cruza(&pr.forma, &r, Contexto::Mira) {
                vistas.insert(id);
                resultado.push(id);
            }
        }
        resultado
    }

    /// As entidades da janela de cantos `p1` e `p2`: `cruzada == false` é a janela (a entidade
    /// entra se todas as primitivas dela estão dentro), `true` é o cruzamento (se alguma encosta).
    /// Sem repetição, na ordem em que aparecem na exibição. Conteúdo de janela do papel e camada
    /// travada nunca entram.
    pub fn entidades_na_janela(
        &self,
        p1: Ponto2D,
        p2: Ponto2D,
        cruzada: bool,
    ) -> Vec<Id<Entidade2D>> {
        let r = RetanguloSelecao::de(p1, p2);
        if !r.finito() {
            return Vec::new();
        }
        let mut posicao: HashMap<Id<Entidade2D>, usize> = HashMap::new();
        // Janela começa valendo (até achar uma primitiva fora); cruzamento começa sem valer.
        let mut ordem: Vec<(Id<Entidade2D>, bool)> = Vec::new();
        for pr in &self.exib.primitivas {
            let Some(id) = pr.origem else { continue };
            let k = match posicao.get(&id) {
                Some(&k) => k,
                None => {
                    if !self.escolhivel(id) {
                        continue;
                    }
                    let k = ordem.len();
                    ordem.push((id, !cruzada));
                    posicao.insert(id, k);
                    k
                }
            };
            if cruzada {
                if !ordem[k].1 {
                    ordem[k].1 = forma_cruza(&pr.forma, &r, Contexto::Janela);
                }
            } else if ordem[k].1 && !forma_dentro(&pr.forma, &r) {
                ordem[k].1 = false;
            }
        }
        ordem
            .into_iter()
            .filter_map(|(id, vale)| vale.then_some(id))
            .collect()
    }

    /// A janela ou o cruzamento de um arrasto do canto `inicio` ao canto `fim`: o sentido decide
    /// o modo ([`e_cruzada`]).
    pub fn entidades_no_arrasto(&self, inicio: Ponto2D, fim: Ponto2D) -> Vec<Id<Entidade2D>> {
        self.entidades_na_janela(inicio, fim, e_cruzada(inicio, fim))
    }

    /// Tudo o que se vê no espaço mostrado, na ordem da exibição, menos o conteúdo de janela do
    /// papel, as entidades de camada travada e as de camada desligada ou congelada (S3).
    pub fn selecionar_tudo(&self) -> Vec<Id<Entidade2D>> {
        let mut vistas: HashSet<Id<Entidade2D>> = HashSet::new();
        let mut resultado = Vec::new();
        for pr in &self.exib.primitivas {
            let Some(id) = pr.origem else { continue };
            if !vistas.insert(id) {
                continue;
            }
            if self.travadas.contains(&id) || self.desligadas.contains(&id) {
                continue;
            }
            resultado.push(id);
        }
        resultado
    }
}

// ---------------------------------------------------------------------------------------
// Seleção
// ---------------------------------------------------------------------------------------

/// O ciclo dos cliques repetidos no mesmo ponto.
#[derive(Clone, Debug)]
struct Ciclo {
    ponto: Ponto2D,
    meio_lado: f64,
    candidatas: Vec<Id<Entidade2D>>,
    indice: usize,
    /// A que o clique anterior somou (nenhuma, se já estava selecionada antes).
    somada: Option<Id<Entidade2D>>,
}

/// O estado da seleção: os `Id`s na ordem em que entraram, um conjunto para consulta rápida e o
/// ciclo dos cliques repetidos. Não tem referência ao documento nem à exibição. Selecionar não
/// muda o documento.
#[derive(Clone, Debug, Default)]
pub struct Selecao {
    ordem: Vec<Id<Entidade2D>>,
    conjunto: HashSet<Id<Entidade2D>>,
    ciclo: Option<Ciclo>,
}

impl Selecao {
    pub fn nova() -> Self {
        Self::default()
    }

    /// Os selecionados, na ordem em que entraram.
    pub fn ids(&self) -> &[Id<Entidade2D>] {
        &self.ordem
    }

    pub fn quantidade(&self) -> usize {
        self.ordem.len()
    }

    pub fn esta_vazia(&self) -> bool {
        self.ordem.is_empty()
    }

    pub fn esta_selecionada(&self, id: Id<Entidade2D>) -> bool {
        self.conjunto.contains(&id)
    }

    /// A única selecionada; `None` com nenhuma ou com mais de uma.
    pub fn unica(&self) -> Option<Id<Entidade2D>> {
        match self.ordem.as_slice() {
            [id] => Some(*id),
            _ => None,
        }
    }

    /// Cabem alças? Acima de [`LIMITE_ENTIDADES_COM_ALCAS`] selecionadas, nenhuma alça.
    pub fn cabem_alcas(&self) -> bool {
        self.ordem.len() <= LIMITE_ENTIDADES_COM_ALCAS
    }

    fn somar_interno(&mut self, id: Id<Entidade2D>) {
        if self.conjunto.insert(id) {
            self.ordem.push(id);
        }
    }

    fn tirar_interno(&mut self, id: Id<Entidade2D>) {
        if self.conjunto.remove(&id) {
            self.ordem.retain(|x| *x != id);
        }
    }

    /// Esquece o ciclo dos cliques (qualquer outra ação já esquece).
    pub fn zerar_ciclo(&mut self) {
        self.ciclo = None;
    }

    /// Esvazia a seleção.
    pub fn limpar(&mut self) {
        self.zerar_ciclo();
        self.ordem.clear();
        self.conjunto.clear();
    }

    /// Troca a seleção inteira pela entidade dada (`None` limpa).
    pub fn definir(&mut self, id: Option<Id<Entidade2D>>) {
        self.limpar();
        if let Some(id) = id {
            self.somar_interno(id);
        }
    }

    /// Soma a entidade (que já está: não repete).
    pub fn somar(&mut self, id: Id<Entidade2D>) {
        self.zerar_ciclo();
        self.somar_interno(id);
    }

    /// Tira a entidade (que não está: não muda nada).
    pub fn tirar(&mut self, id: Id<Entidade2D>) {
        self.zerar_ciclo();
        self.tirar_interno(id);
    }

    /// Soma várias, na ordem dada.
    pub fn somar_varias(&mut self, ids: &[Id<Entidade2D>]) {
        self.zerar_ciclo();
        for id in ids {
            self.somar_interno(*id);
        }
    }

    /// Tira várias numa passada só (custo linear no total, e não no produto).
    pub fn tirar_varias(&mut self, ids: &[Id<Entidade2D>]) {
        self.zerar_ciclo();
        let mut tirou = false;
        for id in ids {
            tirou |= self.conjunto.remove(id);
        }
        if tirou {
            let conjunto = &self.conjunto;
            self.ordem.retain(|x| conjunto.contains(x));
        }
    }

    /// Seleciona a entidade perto de `p` (ou nada, limpando) e devolve a selecionada.
    pub fn selecionar(
        &mut self,
        cenario: &Cenario<'_>,
        p: Ponto2D,
        tol: f64,
    ) -> Option<Id<Entidade2D>> {
        let achada = cenario.achar_entidade(p, tol);
        self.definir(achada);
        achada
    }

    /// Soma as entidades da janela ou do cruzamento de um arrasto de `inicio` a `fim` (o sentido
    /// decide o modo). Devolve quantas entraram na seleção (as que já estavam não contam).
    pub fn somar_arrasto(&mut self, cenario: &Cenario<'_>, inicio: Ponto2D, fim: Ponto2D) -> usize {
        let antes = self.quantidade();
        let achadas = cenario.entidades_no_arrasto(inicio, fim);
        self.somar_varias(&achadas);
        self.quantidade() - antes
    }

    /// Troca a seleção por tudo o que [`Cenario::selecionar_tudo`] devolve.
    pub fn selecionar_tudo(&mut self, cenario: &Cenario<'_>) {
        self.limpar();
        let tudo = cenario.selecionar_tudo();
        self.somar_varias(&tudo);
    }

    /// Clique com a caixa de mira (meio lado `meio_lado`) em `p`: pega a entidade de cima na mira
    /// ([`Cenario::candidatas_na_mira`]) e soma (`tirar == false`) ou tira (`tirar == true`,
    /// Shift). Clique repetido no mesmo ponto (mesmo `p` com folga de meia caixa, mesmo
    /// `meio_lado`, sem Shift, sem outra ação entre os dois): se o clique anterior somou X, este
    /// tira X e soma a próxima candidata de baixo; no fim volta à de cima. Devolve a entidade
    /// afetada (`None` se a mira está vazia).
    pub fn clicar_na_mira(
        &mut self,
        cenario: &Cenario<'_>,
        p: Ponto2D,
        meio_lado: f64,
        tirar: bool,
    ) -> Option<Id<Entidade2D>> {
        // Mesmo ponto: com folga de meia caixa de mira (a mão treme um ou dois pixels).
        let repetido = !tirar
            && self.ciclo.as_ref().is_some_and(|c| {
                c.candidatas.len() > 1
                    && (p.x - c.ponto.x).abs() <= meio_lado / 2.0
                    && (p.y - c.ponto.y).abs() <= meio_lado / 2.0
                    && meio_lado == c.meio_lado
                    && c.somada.is_none_or(|s| self.conjunto.contains(&s))
            });
        if repetido && let Some(mut ciclo) = self.ciclo.take() {
            // Tira a que o clique anterior somou (nenhuma, se ela já estava selecionada antes) e
            // soma a próxima de baixo que não está selecionada (no fim da lista volta à de cima).
            if let Some(s) = ciclo.somada.take() {
                self.tirar_interno(s);
            }
            let n = ciclo.candidatas.len();
            let mut voltas = 0;
            let mut escolhida;
            loop {
                ciclo.indice = (ciclo.indice + 1) % n;
                escolhida = ciclo.candidatas[ciclo.indice];
                voltas += 1;
                if !self.conjunto.contains(&escolhida) || voltas >= n {
                    break;
                }
            }
            if !self.conjunto.contains(&escolhida) {
                self.somar_interno(escolhida);
                ciclo.somada = Some(escolhida);
            }
            self.ciclo = Some(ciclo);
            return Some(escolhida);
        }
        self.zerar_ciclo();
        let candidatas = cenario.candidatas_na_mira(p, meio_lado);
        let primeira = *candidatas.first()?;
        if tirar {
            // Tira a primeira selecionada, de cima para baixo: a de cima pode não estar na seleção.
            let mut afetada = primeira;
            if let Some(&sel) = candidatas.iter().find(|c| self.conjunto.contains(c)) {
                afetada = sel;
                self.tirar_interno(sel);
            }
            return Some(afetada);
        }
        let mut ciclo = Ciclo {
            ponto: p,
            meio_lado,
            candidatas,
            indice: 0,
            somada: None,
        };
        if !self.conjunto.contains(&primeira) {
            self.somar_interno(primeira);
            ciclo.somada = Some(primeira);
        }
        self.ciclo = Some(ciclo);
        Some(primeira)
    }

    /// Tira da seleção o que não está mais no documento (depois de desfazer, por exemplo): só
    /// valem as entidades do modelo e das folhas. Devolve as que saíram. (`FiltrarSelecao` do
    /// original.)
    pub fn filtrar(&mut self, documento: &Documento2D) -> Vec<Id<Entidade2D>> {
        if self.ordem.is_empty() {
            return Vec::new();
        }
        let mut existentes: HashSet<Id<Entidade2D>> = HashSet::new();
        let folhas = documento.folhas.iter().map(|f| f.entidades.as_slice());
        for lista in std::iter::once(documento.modelo.as_slice()).chain(folhas) {
            for e in lista {
                if self.conjunto.contains(&e.id) {
                    existentes.insert(e.id);
                }
            }
        }
        self.tirar_os_que_nao_existem(&existentes)
    }

    /// Tira da seleção as entidades de **camada travada** (a camada travada não se seleciona nem se
    /// altera) e as que não estão mais no documento. Devolve as que saíram. Serve para a seleção
    /// feita antes de a camada ser travada, ou montada pela API: o clique, a janela e "tudo" já não
    /// escolhem a entidade travada, e as funções de edição também a recusam (M1 da revisão do
    /// PR 34).
    pub fn filtrar_travadas(&mut self, documento: &Documento2D) -> Vec<Id<Entidade2D>> {
        let mut fora = self.filtrar(documento);
        let travadas: HashSet<String> = documento
            .camadas
            .iter()
            .filter(|c| c.travada)
            .map(|c| c.nome.to_lowercase())
            .collect();
        if travadas.is_empty() || self.ordem.is_empty() {
            return fora;
        }
        let ids: HashSet<Id<Entidade2D>> = self.conjunto.clone();
        let mut travados: HashSet<Id<Entidade2D>> = HashSet::new();
        let folhas = documento.folhas.iter().map(|f| f.entidades.as_slice());
        for lista in std::iter::once(documento.modelo.as_slice()).chain(folhas) {
            for e in lista {
                if ids.contains(&e.id) && travadas.contains(&e.comuns.camada.to_lowercase()) {
                    travados.insert(e.id);
                }
            }
        }
        // Na ordem da seleção.
        let ordem: Vec<Id<Entidade2D>> = self
            .ordem
            .iter()
            .copied()
            .filter(|id| travados.contains(id))
            .collect();
        if !ordem.is_empty() {
            self.tirar_varias(&ordem);
            fora.extend(ordem);
        }
        fora
    }

    /// Como [`Selecao::filtrar_travadas`], mas a camada travada vem do `cenario` (a exibição que a
    /// tela mostra), e não do documento: tira as que não existem mais e as que o cenário diz
    /// travadas.
    pub fn filtrar_com_cenario(
        &mut self,
        documento: &Documento2D,
        cenario: &Cenario<'_>,
    ) -> Vec<Id<Entidade2D>> {
        let mut fora = self.filtrar(documento);
        let travadas: Vec<Id<Entidade2D>> = self
            .ordem
            .iter()
            .copied()
            .filter(|&id| cenario.travada(id))
            .collect();
        if !travadas.is_empty() {
            self.tirar_varias(&travadas);
            fora.extend(travadas);
        }
        fora
    }

    /// Como [`Selecao::filtrar`], com o índice do documento (sem varrer as listas). O índice tem de
    /// estar em dia com o documento; a entidade que o índice não acha (ou acha só num bloco) sai.
    pub fn filtrar_com_indice(
        &mut self,
        documento: &Documento2D,
        indice: &IndiceEntidades,
    ) -> Vec<Id<Entidade2D>> {
        let existentes: HashSet<Id<Entidade2D>> = self
            .ordem
            .iter()
            .copied()
            .filter(|id| {
                indice.entidade(documento, *id).is_some()
                    && indice
                        .posicao(*id)
                        .is_some_and(|p| !matches!(p.lista, crate::indice::ListaRef::Bloco(_)))
            })
            .collect();
        self.tirar_os_que_nao_existem(&existentes)
    }

    fn tirar_os_que_nao_existem(
        &mut self,
        existentes: &HashSet<Id<Entidade2D>>,
    ) -> Vec<Id<Entidade2D>> {
        let fora: Vec<Id<Entidade2D>> = self
            .ordem
            .iter()
            .copied()
            .filter(|id| !existentes.contains(id))
            .collect();
        if !fora.is_empty() {
            self.tirar_varias(&fora);
        }
        fora
    }
}
