//! Os modos de entrada de pontos como **dados**: o que a tela guarda entre um clique e outro e
//! que decide qual ponto sai de um clique. Sem teclado, sem tempo, sem tela.
//!
//! - [`ModosDeEntrada`]: ortogonal (F8), polar (F10), grade visível (F7), salto em passos (F9),
//!   captura permanente (F3) e rastreamento de captura (F11). **Ortogonal e polar se desligam um
//!   ao outro** (caso P6): ligar um desliga o outro, e os dois ficam desligados juntos quando o
//!   usuário desliga o que estava ligado. Os campos são privados justamente para que não exista
//!   estado com os dois ligados.
//! - [`EntradaDePontos`]: os modos, os tipos de captura ligados, o raio e o **passe-substituto**
//!   digitado (`END`, `MID`, `CEN`, `INT`, `PER`, `TAN`, `NEA`, `QUA`, `NOD`, `INS`, `EXT`, `PAR`,
//!   `APP`, e `GCE`; várias separadas por vírgula valem juntas): vale **só para o próximo clique**
//!   (caso P5), manda sobre os tipos ligados (e sobre o F3 desligado) e some depois do clique.
//!   `NON` desliga a captura para o próximo clique.
//!
//! # Quem manda no ponto de um clique
//!
//! 1. a **captura** de pontos, se algum tipo está valendo e achou algo (o ponto capturado vale
//!    mesmo com ortogonal, polar ou salto ligados, como no AutoCAD);
//! 2. senão, o ponto do cursor passa pelo **salto em passos** (arredonda para a grade) e depois
//!    pela **restrição** ortogonal ou polar em relação ao ponto base;
//! 3. senão, o cursor como está.

use std::fmt;

use modelo::Ponto2D;

use super::geometria::{finito, pt};
use super::{Captura, Consulta, FonteDeCaptura, Grade, TipoCaptura, TiposLigados, raio_valido};

/// A tolerância angular do rastreamento polar, em graus: o cursor a até isto de um múltiplo do
/// incremento é levado para ele. Escolha nossa (a especificação não dá o valor).
pub const TOLERANCIA_POLAR_GRAUS: f64 = 5.0;

/// Os modos de entrada de pontos. Ver o módulo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModosDeEntrada {
    ortogonal: bool,
    polar: bool,
    /// Grade visível (F7). Só desenho; não prende o cursor.
    pub grade_visivel: bool,
    salto: bool,
    /// O passo do salto e da grade, em unidades do desenho.
    pub passo: f64,
    /// Captura de pontos permanente ligada (F3).
    pub captura_permanente: bool,
    /// Rastreamento de captura ligado (F11).
    pub rastreamento: bool,
    /// O incremento do rastreamento polar, em graus (padrão 90).
    pub incremento_polar: f64,
}

impl Default for ModosDeEntrada {
    fn default() -> Self {
        ModosDeEntrada {
            ortogonal: false,
            polar: false,
            grade_visivel: false,
            salto: false,
            passo: 10.0,
            captura_permanente: true,
            rastreamento: false,
            incremento_polar: 90.0,
        }
    }
}

impl ModosDeEntrada {
    pub fn ortogonal(&self) -> bool {
        self.ortogonal
    }

    pub fn polar(&self) -> bool {
        self.polar
    }

    pub fn salto(&self) -> bool {
        self.salto
    }

    /// Liga ou desliga o ortogonal. **Ligar desliga o polar** (caso P6).
    pub fn definir_ortogonal(&mut self, ligado: bool) {
        self.ortogonal = ligado;
        if ligado {
            self.polar = false;
        }
    }

    /// Liga ou desliga o polar. **Ligar desliga o ortogonal**.
    pub fn definir_polar(&mut self, ligado: bool) {
        self.polar = ligado;
        if ligado {
            self.ortogonal = false;
        }
    }

    /// F8.
    pub fn alternar_ortogonal(&mut self) {
        self.definir_ortogonal(!self.ortogonal);
    }

    /// F10.
    pub fn alternar_polar(&mut self) {
        self.definir_polar(!self.polar);
    }

    /// F9.
    pub fn alternar_salto(&mut self) {
        self.salto = !self.salto;
    }

    pub fn definir_salto(&mut self, ligado: bool) {
        self.salto = ligado;
    }

    /// F7.
    pub fn alternar_grade_visivel(&mut self) {
        self.grade_visivel = !self.grade_visivel;
    }

    /// F3.
    pub fn alternar_captura_permanente(&mut self) {
        self.captura_permanente = !self.captura_permanente;
    }

    /// F11.
    pub fn alternar_rastreamento(&mut self) {
        self.rastreamento = !self.rastreamento;
    }

    /// A grade do salto, se ele está ligado e o passo serve.
    pub fn grade(&self) -> Option<Grade> {
        (self.salto && self.passo.is_finite() && self.passo > 0.0).then_some(Grade {
            origem: Ponto2D::novo(0.0, 0.0),
            passo: self.passo,
        })
    }

    /// O cursor depois do salto em passos e da restrição ortogonal ou polar em relação a `base`.
    /// Cursor que não é finito volta como veio. Sem `base` só há o salto.
    pub fn restringir(&self, base: Option<Ponto2D>, cursor: Ponto2D) -> Ponto2D {
        if !finito(cursor) {
            return cursor;
        }
        let mut p = cursor;
        if let Some(g) = self.grade() {
            let a = |v: f64| (v / g.passo).round() * g.passo;
            let q = pt(a(p.x), a(p.y));
            if finito(q) {
                p = q;
            }
        }
        let Some(b) = base.filter(|b| finito(*b)) else {
            return p;
        };
        if self.ortogonal {
            return ao_eixo(b, p);
        }
        if self.polar {
            return a_angulo_polar(b, p, self.incremento_polar, TOLERANCIA_POLAR_GRAUS);
        }
        p
    }
}

/// O ponto levado ao eixo (horizontal ou vertical por `base`) que mais se aproxima do cursor.
fn ao_eixo(base: Ponto2D, p: Ponto2D) -> Ponto2D {
    if (p.x - base.x).abs() >= (p.y - base.y).abs() {
        pt(p.x, base.y)
    } else {
        pt(base.x, p.y)
    }
}

/// O ponto levado ao múltiplo de `incremento` graus mais perto do ângulo do cursor, se estiver a
/// até `tolerancia` graus dele; senão, o próprio cursor. A distância à base se mantém.
fn a_angulo_polar(base: Ponto2D, p: Ponto2D, incremento: f64, tolerancia: f64) -> Ponto2D {
    let (dx, dy) = (p.x - base.x, p.y - base.y);
    let d = dx.hypot(dy);
    if !(d > 0.0 && incremento.is_finite() && incremento > 0.0) {
        return p;
    }
    let graus = dy.atan2(dx).to_degrees();
    let alvo = (graus / incremento).round() * incremento;
    if (graus - alvo).abs() > tolerancia {
        return p;
    }
    let (s, c) = alvo.to_radians().sin_cos();
    let q = pt(base.x + d * c, base.y + d * s);
    if finito(q) { q } else { p }
}

/// O passe-substituto: o que vale **só para o próximo clique**.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passe {
    /// Só estes tipos (a captura permanente fica de lado).
    Tipos(TiposLigados),
    /// `NON`: nenhuma captura.
    Nenhum,
}

/// Por que um texto digitado não é um passe-substituto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroDePasse {
    /// Texto vazio.
    Vazio,
    /// Sigla que não existe (o texto como veio).
    Desconhecido(String),
}

impl fmt::Display for ErroDePasse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDePasse::Vazio => f.write_str("Digite a sigla da captura (por exemplo END)."),
            ErroDePasse::Desconhecido(s) => write!(
                f,
                "Captura desconhecida: «{s}». Use END, MID, CEN, INT, PER, TAN, NEA, QUA, NOD, \
                 INS, EXT, PAR, APP ou NON."
            ),
        }
    }
}

impl std::error::Error for ErroDePasse {}

impl Passe {
    /// Lê o que o usuário digitou: uma sigla, várias separadas por vírgula (`END,MID`) ou `NON`.
    /// Sem diferença de maiúsculas e minúsculas. `NON` junto de outra sigla é recusado.
    pub fn de_texto(texto: &str) -> Result<Passe, ErroDePasse> {
        if texto.trim().is_empty() {
            return Err(ErroDePasse::Vazio);
        }
        let mut tipos = TiposLigados::NENHUM;
        let mut nenhum = false;
        for parte in texto.split(',') {
            let p = parte.trim();
            if p.eq_ignore_ascii_case("NON") {
                nenhum = true;
            } else if let Some(t) = TipoCaptura::de_sigla(p) {
                tipos = tipos.com(t);
            } else {
                return Err(ErroDePasse::Desconhecido(p.chars().take(32).collect()));
            }
        }
        match (nenhum, tipos.e_vazio()) {
            (true, true) => Ok(Passe::Nenhum),
            (true, false) => Err(ErroDePasse::Desconhecido(texto.chars().take(32).collect())),
            _ => Ok(Passe::Tipos(tipos)),
        }
    }
}

/// O resultado de um clique.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PontoClicado {
    /// O ponto que o clique marca.
    pub ponto: Ponto2D,
    /// O que a captura achou, se achou (o marcador na tela e a entidade de origem).
    pub captura: Option<Captura>,
}

/// Os modos, os tipos ligados, o raio e o passe do próximo clique. Ver o módulo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntradaDePontos {
    pub modos: ModosDeEntrada,
    ligados: TiposLigados,
    raio_px: f64,
    passe: Option<Passe>,
}

impl Default for EntradaDePontos {
    fn default() -> Self {
        EntradaDePontos {
            modos: ModosDeEntrada::default(),
            ligados: TiposLigados::padrao(),
            raio_px: super::RAIO_PADRAO_PX,
            passe: None,
        }
    }
}

impl EntradaDePontos {
    /// Os tipos de captura permanente ligados.
    pub fn ligados(&self) -> TiposLigados {
        self.ligados
    }

    pub fn definir_ligados(&mut self, tipos: TiposLigados) {
        self.ligados = tipos;
    }

    /// Liga ou desliga um tipo da captura permanente.
    pub fn definir_tipo(&mut self, tipo: TipoCaptura, ligado: bool) {
        self.ligados = if ligado {
            self.ligados.com(tipo)
        } else {
            self.ligados.sem(tipo)
        };
    }

    /// O raio de captura em pixels (sempre de 4 a 40).
    pub fn raio_px(&self) -> f64 {
        self.raio_px
    }

    /// Muda o raio: vai ao intervalo de 4 a 40; número que não é finito volta ao padrão (25).
    pub fn definir_raio_px(&mut self, raio_px: f64) {
        self.raio_px = raio_valido(raio_px);
    }

    /// O passe do próximo clique, se houver.
    pub fn passe(&self) -> Option<Passe> {
        self.passe
    }

    /// Digita o passe-substituto (`END`, `MID`...; `NON`): vale para o próximo clique.
    pub fn digitar_passe(&mut self, texto: &str) -> Result<Passe, ErroDePasse> {
        let p = Passe::de_texto(texto)?;
        self.passe = Some(p);
        Ok(p)
    }

    /// Esc: esquece o passe.
    pub fn cancelar_passe(&mut self) {
        self.passe = None;
    }

    /// Os tipos que valem **agora** (para a prévia e para o clique): o passe, se houver; senão,
    /// os ligados se a captura permanente (F3) está ligada. O salto em passos **não** entra aqui:
    /// ele arredonda o cursor em [`ModosDeEntrada::restringir`] (e só vira candidato de captura
    /// se o tipo [`TipoCaptura::Grade`] estiver entre os ligados).
    pub fn tipos_efetivos(&self) -> TiposLigados {
        match self.passe {
            Some(Passe::Tipos(t)) => t,
            Some(Passe::Nenhum) => TiposLigados::NENHUM,
            None if self.modos.captura_permanente => self.ligados,
            None => TiposLigados::NENHUM,
        }
    }

    /// A consulta de captura para o cursor (a escala é em unidades do desenho por pixel).
    pub fn consulta(&self, cursor: Ponto2D, escala: f64, base: Option<Ponto2D>) -> Consulta {
        let mut c = Consulta::nova(cursor, escala)
            .com_tipos(self.tipos_efetivos())
            .com_raio_px(self.raio_px);
        c.ponto_base = base;
        // A grade só vale com o salto ligado e fora de um passe (o passe manda).
        c.grade = if self.passe.is_none() {
            self.modos.grade()
        } else {
            None
        };
        c
    }

    /// O que o cursor captura agora, **sem** gastar o passe (a prévia do marcador enquanto o
    /// mouse se move).
    pub fn capturar_previa(
        &self,
        fonte: &FonteDeCaptura,
        cursor: Ponto2D,
        escala: f64,
        base: Option<Ponto2D>,
    ) -> Option<Captura> {
        fonte.capturar(&self.consulta(cursor, escala, base))
    }

    /// O clique: o ponto marcado, e **gasta o passe** (some depois do clique, ache ou não).
    pub fn clicar(
        &mut self,
        fonte: &FonteDeCaptura,
        cursor: Ponto2D,
        escala: f64,
        base: Option<Ponto2D>,
    ) -> PontoClicado {
        let captura = self.capturar_previa(fonte, cursor, escala, base);
        self.passe = None;
        let ponto = match captura {
            Some(c) => c.ponto,
            None => self.modos.restringir(base, cursor),
        };
        PontoClicado { ponto, captura }
    }
}
