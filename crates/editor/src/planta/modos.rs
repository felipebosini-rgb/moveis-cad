//! Os modos de entrada da planta (ortogonal, polar, captura, grade, salto, entrada dinâmica), o
//! tamanho da mira e as teclas que a tela repassa.
//!
//! Os modos de pontos são os do `cad2d` ([`EntradaDePontos`]: F3, F7, F8, F9, F10, F11, o raio da
//! captura e o passe digitado); aqui se acrescentam a **entrada dinâmica** (F12; só o estado e os
//! campos, a tela desenha as caixinhas) e o **tamanho da mira**.
//!
//! # Teclas
//!
//! A tela não decide o que cada tecla faz: traduz a tecla do sistema para um
//! [`TeclaDeComando`] e chama [`Planta::tecla`](super::Planta::tecla).

use modelo::Ponto2D;

use cad2d::captura::EntradaDePontos;

use super::linha::numero_de_texto;

/// A mira (a caixa do clique de seleção) mede de 0 a 50, como no AutoCAD (`PICKBOX`; padrão 3).
/// Aqui o número é o **meio lado em pixels** (a caixa de 3 tem 7 pixels).
pub const MIRA_PADRAO: u8 = 3;
/// A maior mira.
pub const MIRA_MAXIMA: u8 = 50;

/// As teclas que importam para a planta, já traduzidas pela tela.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TeclaDeComando {
    /// Termina o pedido (ou repete o último comando, sem comando ativo).
    Enter,
    /// Igual ao Enter fora do texto (como no AutoCAD).
    Espaco,
    /// Cancela o comando, a seleção ou o arrasto.
    Esc,
    /// Passa de um campo da entrada dinâmica ao seguinte.
    Tab,
    /// Apaga a seleção (sem comando ativo).
    Delete,
    /// Histórico dos comandos digitados: o anterior.
    SetaCima,
    /// Histórico dos comandos digitados: o seguinte.
    SetaBaixo,
    /// Captura de pontos permanente.
    F3,
    /// Grade visível.
    F7,
    /// Ortogonal.
    F8,
    /// Salto em passos.
    F9,
    /// Rastreamento polar.
    F10,
    /// Rastreamento de captura.
    F11,
    /// Entrada dinâmica.
    F12,
    /// Selecionar tudo.
    CtrlA,
    /// Desfazer (um passo por comando).
    CtrlZ,
    /// Refazer.
    CtrlY,
    /// Liga e desliga o ciclo de seleção (lista dos objetos sob a mira).
    CtrlW,
}

/// Um campo da entrada dinâmica (o comprimento ou o ângulo da caixinha junto ao cursor).
#[derive(Clone, Debug, PartialEq)]
pub struct CampoDinamico {
    pub rotulo: &'static str,
    /// O valor de agora (o travado, se houver; senão o do cursor).
    pub valor: f64,
    pub travado: bool,
    /// É o campo que recebe o que se digita.
    pub ativo: bool,
    /// O que já foi digitado nele e ainda não foi confirmado.
    pub digitado: String,
}

/// A entrada dinâmica (F12): o estado e os campos. Não desenha nada.
///
/// Com um ponto base, há dois campos: comprimento e ângulo. **Tab** passa de um ao outro; o que se
/// digita num campo e se confirma (Tab ou Enter) o **trava** naquele valor: o ponto resultante usa o
/// valor travado e a direção ou a distância do cursor no outro.
#[derive(Clone, Debug, PartialEq)]
pub struct EntradaDinamica {
    pub ligada: bool,
    ativo: usize,
    travados: [Option<f64>; 2],
    digitado: String,
}

impl Default for EntradaDinamica {
    fn default() -> Self {
        EntradaDinamica {
            ligada: true,
            ativo: 0,
            travados: [None, None],
            digitado: String::new(),
        }
    }
}

impl EntradaDinamica {
    /// F12.
    pub fn alternar(&mut self) {
        self.ligada = !self.ligada;
        self.limpar();
    }

    /// Esquece o que estava travado e digitado (a cada ponto marcado e a cada Esc).
    pub fn limpar(&mut self) {
        self.ativo = 0;
        self.travados = [None, None];
        self.digitado.clear();
    }

    /// Os dois campos estão travados?
    pub fn travados_todos(&self) -> bool {
        self.travados.iter().all(Option::is_some)
    }

    /// Há algo digitado e ainda não confirmado?
    pub fn digitando(&self) -> bool {
        !self.digitado.is_empty()
    }

    /// Algum campo está travado?
    pub fn tem_travado(&self) -> bool {
        self.travados.iter().any(Option::is_some)
    }

    /// Os campos para o cursor em `cursor` e o ponto base `base` (sem base ou desligada, nenhum).
    pub fn campos(&self, base: Option<Ponto2D>, cursor: Ponto2D) -> Vec<CampoDinamico> {
        let Some(base) = base.filter(|_| self.ligada) else {
            return Vec::new();
        };
        let (dist, ang) = polar(base, cursor);
        [("Comprimento", dist), ("Ângulo", ang)]
            .into_iter()
            .enumerate()
            .map(|(i, (rotulo, v))| CampoDinamico {
                rotulo,
                valor: self.travados[i].unwrap_or(v),
                travado: self.travados[i].is_some(),
                ativo: self.ativo == i,
                digitado: if self.ativo == i {
                    self.digitado.clone()
                } else {
                    String::new()
                },
            })
            .collect()
    }

    /// Digita um caractere no campo ativo (só os de número).
    pub fn digitar(&mut self, c: char) {
        if (c.is_ascii_digit() || matches!(c, '.' | ',' | '-')) && self.digitado.len() < 24 {
            self.digitado.push(c);
        }
    }

    /// Apaga o último caractere digitado.
    pub fn apagar(&mut self) {
        self.digitado.pop();
    }

    /// Confirma o que foi digitado: trava o campo ativo. Texto vazio ou que não é número não trava
    /// nada. Devolve se travou.
    pub fn confirmar(&mut self) -> bool {
        let travou = match numero_de_texto(&self.digitado) {
            Ok(v) => {
                // Comprimento negativo ou zero não é uma distância.
                if self.ativo == 0 && v <= 0.0 {
                    false
                } else {
                    self.travados[self.ativo] = Some(v);
                    true
                }
            }
            Err(_) => false,
        };
        self.digitado.clear();
        travou
    }

    /// Tab: confirma o que há no campo ativo e passa ao outro.
    pub fn tab(&mut self) {
        self.confirmar();
        self.ativo = (self.ativo + 1) % 2;
    }

    /// O ponto que os campos travados dão a partir de `base`, na direção ou à distância do cursor.
    /// Sem nada travado é o próprio cursor.
    pub fn resolver(&self, base: Ponto2D, cursor: Ponto2D) -> Ponto2D {
        if !self.ligada || !self.tem_travado() {
            return cursor;
        }
        let (dist, ang) = polar(base, cursor);
        let d = self.travados[0].unwrap_or(dist);
        let a = self.travados[1].unwrap_or(ang);
        let (s, c) = a.to_radians().sin_cos();
        let p = Ponto2D::novo(base.x + d * c, base.y + d * s);
        if p.x.is_finite() && p.y.is_finite() {
            p
        } else {
            cursor
        }
    }
}

/// Distância e ângulo (graus, de 0 a 360) de `base` a `p`.
pub fn polar(base: Ponto2D, p: Ponto2D) -> (f64, f64) {
    let (dx, dy) = (p.x - base.x, p.y - base.y);
    let d = dx.hypot(dy);
    let mut a = dy.atan2(dx).to_degrees();
    if a < 0.0 {
        a += 360.0;
    }
    if !(d.is_finite() && a.is_finite()) {
        return (0.0, 0.0);
    }
    (d, a)
}

/// Todos os modos de entrada da planta.
#[derive(Clone, Copy, Debug)]
pub struct Modos {
    pub entrada: EntradaDePontos,
    mira: u8,
    /// Ciclo de seleção (Ctrl+W): o quadro traz a lista dos objetos sob a mira (a tela a mostra). O
    /// clique repetido no mesmo ponto percorre os objetos sobrepostos sempre, com ou sem a lista.
    pub ciclo_de_selecao: bool,
    /// Destaque do objeto sob o cursor (`SELECTIONPREVIEW`: sem comando e nos pedidos de seleção).
    pub destaque: bool,
}

impl Default for Modos {
    fn default() -> Self {
        Modos {
            entrada: EntradaDePontos::default(),
            mira: MIRA_PADRAO,
            ciclo_de_selecao: false,
            destaque: true,
        }
    }
}

impl Modos {
    /// O tamanho da mira, de 0 a 50.
    pub fn mira(&self) -> u8 {
        self.mira
    }

    /// Muda a mira (acima de 50 vale 50).
    pub fn definir_mira(&mut self, mira: u8) {
        self.mira = mira.min(MIRA_MAXIMA);
    }

    /// O meio lado da caixa de mira, em pixels (no mínimo 1: mira 0 ainda acha o que está debaixo
    /// do pixel).
    pub fn mira_em_pixels(&self) -> f64 {
        f64::from(self.mira).max(1.0)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn p(x: f64, y: f64) -> Ponto2D {
        Ponto2D::novo(x, y)
    }

    #[test]
    fn mira_vai_de_0_a_50() {
        let mut m = Modos::default();
        assert_eq!(m.mira(), 3);
        m.definir_mira(200);
        assert_eq!(m.mira(), 50);
        m.definir_mira(0);
        assert_eq!(m.mira_em_pixels(), 1.0);
    }

    #[test]
    fn campos_so_com_base_e_ligada() {
        let mut d = EntradaDinamica::default();
        assert!(d.campos(None, p(1.0, 1.0)).is_empty());
        let c = d.campos(Some(p(0.0, 0.0)), p(3.0, 4.0));
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].rotulo, "Comprimento");
        assert!((c[0].valor - 5.0).abs() < 1e-12);
        assert!((c[1].valor - 53.130_102_354_155_98).abs() < 1e-9);
        assert!(c[0].ativo && !c[1].ativo);
        d.alternar();
        assert!(d.campos(Some(p(0.0, 0.0)), p(3.0, 4.0)).is_empty());
    }

    #[test]
    fn tab_passa_ao_angulo_e_o_valor_digitado_trava_o_campo() {
        let mut d = EntradaDinamica::default();
        for c in "100".chars() {
            d.digitar(c);
        }
        d.tab();
        let c = d.campos(Some(p(0.0, 0.0)), p(3.0, 4.0));
        assert!(c[0].travado && (c[0].valor - 100.0).abs() < 1e-12);
        assert!(c[1].ativo);
        // O ponto: 100 de comprimento na direção do cursor.
        let r = d.resolver(p(0.0, 0.0), p(3.0, 4.0));
        assert!(
            (r.x - 60.0).abs() < 1e-9 && (r.y - 80.0).abs() < 1e-9,
            "{r:?}"
        );
        // Travar o ângulo também.
        for c in "90".chars() {
            d.digitar(c);
        }
        assert!(d.confirmar());
        let r = d.resolver(p(10.0, 10.0), p(3.0, 4.0));
        assert!(
            (r.x - 10.0).abs() < 1e-9 && (r.y - 110.0).abs() < 1e-9,
            "{r:?}"
        );
        d.limpar();
        assert_eq!(d.resolver(p(0.0, 0.0), p(3.0, 4.0)), p(3.0, 4.0));
    }

    #[test]
    fn digitado_hostil_nao_trava() {
        let mut d = EntradaDinamica::default();
        for c in "abc".chars() {
            d.digitar(c);
        }
        assert!(!d.confirmar());
        for c in "-5".chars() {
            d.digitar(c);
        }
        assert!(!d.confirmar(), "comprimento negativo não trava");
        for c in "9".repeat(60).chars() {
            d.digitar(c);
        }
        assert!(
            !d.confirmar(),
            "número gigante não trava (30 dígitos, teto de 24 digitados)"
        );
        assert!(!d.tem_travado());
    }
}
