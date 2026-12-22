//! Apoio dos testes da aba Planta (etapa 5D-2): uma "mesa" que conduz a sessão **pelos mesmos
//! eventos que a janela emite**, sem janela e sem GPU.
//!
//! - O mouse chega como a janela o entrega: botão (0, 1, 2), tipo (0 apertou, 1 soltou, 2 moveu),
//!   pixels físicos e modificadores, por [`EstadoDaPlanta::ponteiro`].
//! - O teclado chega como o Slint o entrega (texto da tecla e modificadores), passa pelo
//!   roteamento ([`crate::teclado::rotear`]) e vai para onde ele manda: o campo de texto (aqui, um
//!   `String`), a sessão ([`EstadoDaPlanta::destino`]) ou o atalho do arquivo (guardado em
//!   [`Mesa::atalhos`]).
//! - O quadro é pedido como a janela o pede ([`EstadoDaPlanta::preparar`]).

use std::time::Instant;

use editor::planta::Ferramenta2D;
use editor::{Modificadores, Sessao};
use modelo::{Entidade2D, Forma2D, Ponto2D, Projeto};

use crate::planta_ui::{EstadoDaPlanta, Preparado};
use crate::teclado::{AtalhoDeArquivo, Destino, EstadoDaTela, EstadoDoCampo, Foco, rotear};

/// Tamanho da área da planta que os testes usam, em pixels.
pub const TAMANHO: (u32, u32) = (1000, 700);

pub struct Mesa {
    pub sessao: Sessao,
    pub planta: EstadoDaPlanta,
    /// O que está escrito no campo de texto da linha de comando.
    pub campo: String,
    /// Os atalhos do arquivo (Ctrl+N, O, S...) que o teclado pediu.
    pub atalhos: Vec<AtalhoDeArquivo>,
    pub foco: Foco,
}

pub fn ponto(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

impl Mesa {
    pub fn com_projeto(projeto: Projeto) -> Self {
        Self::com_sessao(Sessao::com_projeto(projeto))
    }

    pub fn com_sessao(sessao: Sessao) -> Self {
        let mut m = Mesa {
            sessao,
            planta: EstadoDaPlanta::default(),
            campo: String::new(),
            atalhos: Vec::new(),
            foco: Foco::Planta,
        };
        m.quadro();
        m
    }

    /// Um quadro, como a janela o pede a cada mudança.
    pub fn quadro(&mut self) -> Preparado {
        self.planta.preparar(&mut self.sessao, 0, TAMANHO, 1.0)
    }

    // ------------------------------------------------------------------ mouse

    pub fn px(&self, p: Ponto2D) -> (f64, f64) {
        self.sessao.planta().visao().para_tela(p)
    }

    fn evento(&mut self, botao: i32, tipo: i32, p: Ponto2D, mods: Modificadores) {
        let (x, y) = self.px(p);
        self.planta
            .ponteiro(&mut self.sessao, botao, tipo, x, y, mods, Instant::now());
    }

    pub fn mover(&mut self, p: Ponto2D) {
        self.evento(3, 2, p, Modificadores::NENHUM);
    }

    /// Clique esquerdo: o mouse anda até o ponto, aperta e solta.
    pub fn clicar(&mut self, p: Ponto2D) {
        self.clicar_com(p, Modificadores::NENHUM);
    }

    pub fn clicar_com(&mut self, p: Ponto2D, mods: Modificadores) {
        self.evento(0, 2, p, mods);
        self.evento(0, 0, p, mods);
        self.evento(0, 1, p, mods);
    }

    /// Clique direito (Enter com comando ativo).
    pub fn clicar_direito(&mut self, p: Ponto2D) {
        self.evento(2, 2, p, Modificadores::NENHUM);
        self.evento(2, 0, p, Modificadores::NENHUM);
        self.evento(2, 1, p, Modificadores::NENHUM);
    }

    /// Arrasta com o botão esquerdo de `a` até `b`, com passos no meio.
    pub fn arrastar(&mut self, a: Ponto2D, b: Ponto2D) {
        self.evento(0, 2, a, Modificadores::NENHUM);
        self.evento(0, 0, a, Modificadores::NENHUM);
        for k in 1..=4 {
            let t = f64::from(k) / 4.0;
            self.evento(
                0,
                2,
                ponto(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t),
                Modificadores::NENHUM,
            );
        }
        self.evento(0, 1, b, Modificadores::NENHUM);
    }

    /// Arrasta com o botão do meio (desloca a vista) em pixels.
    pub fn deslocar_com_o_meio(&mut self, de: (f64, f64), para: (f64, f64)) {
        let agora = Instant::now();
        let m = Modificadores::NENHUM;
        self.planta
            .ponteiro(&mut self.sessao, 1, 0, de.0, de.1, m, agora);
        for k in 1..=4 {
            let t = f64::from(k) / 4.0;
            self.planta.ponteiro(
                &mut self.sessao,
                1,
                2,
                de.0 + (para.0 - de.0) * t,
                de.1 + (para.1 - de.1) * t,
                m,
                agora,
            );
        }
        self.planta
            .ponteiro(&mut self.sessao, 1, 1, para.0, para.1, m, agora);
    }

    /// A roda do mouse em `(x, y)` (rolagem do Slint: 60 por passo, positiva aproxima).
    pub fn roda(&mut self, delta: f64, x: f64, y: f64) {
        self.planta.roda(&mut self.sessao, delta, x, y);
    }

    // ------------------------------------------------------------------ teclado

    /// Uma tecla como o Slint a entrega. Devolve o destino que o roteamento escolheu.
    pub fn tecla(&mut self, texto: &str, ctrl: bool, shift: bool) -> Destino {
        let campo = EstadoDoCampo {
            vazio: self.campo.is_empty(),
            pedindo_texto: self.sessao.planta().pedindo_texto(),
        };
        let destino = rotear(
            self.foco,
            texto,
            ctrl,
            shift,
            false,
            campo,
            EstadoDaTela::LIVRE,
        );
        match destino {
            Destino::Arquivo(a) => self.atalhos.push(a),
            Destino::CampoDeTexto => {
                let mut cs = texto.chars();
                if let (Some(c), None) = (cs.next(), cs.next())
                    && !c.is_control()
                    && !ctrl
                {
                    self.campo.push(c);
                }
                if texto == "\u{8}" {
                    self.campo.pop();
                }
            }
            Destino::Planta(_) | Destino::EnviarLinha => {
                let efeito = self.planta.destino(&mut self.sessao, destino, &self.campo);
                if let Some(t) = efeito.texto {
                    self.campo = t;
                }
            }
            Destino::Vista3d | Destino::ApagarNaVista | Destino::Ignorada => {}
        }
        destino
    }

    /// Digita o texto tecla por tecla (sem Enter).
    pub fn escrever(&mut self, texto: &str) {
        for c in texto.chars() {
            self.tecla(&c.to_string(), false, false);
        }
    }

    /// Digita o texto e dá Enter.
    pub fn digitar(&mut self, texto: &str) {
        self.escrever(texto);
        self.tecla("\n", false, false);
    }

    pub fn digitar_tudo(&mut self, linhas: &[&str]) {
        for l in linhas {
            self.digitar(l);
        }
    }

    pub fn esc(&mut self) {
        self.tecla("\u{1b}", false, false);
    }

    pub fn enter(&mut self) {
        self.tecla("\n", false, false);
    }

    pub fn ctrl(&mut self, letra: &str) {
        self.tecla(letra, true, false);
    }

    // ------------------------------------------------------------------ botões

    pub fn botao(&mut self, f: Ferramenta2D) {
        self.planta.acionar(&mut self.sessao, f);
    }

    // ------------------------------------------------------------------ leitura

    pub fn prompt(&mut self) -> String {
        self.quadro().rotulos.prompt
    }

    /// As mensagens da linha de comando (para procurar uma frase).
    pub fn mensagens(&self) -> String {
        self.sessao
            .planta()
            .linha_de_comando()
            .linhas()
            .iter()
            .map(|l| l.texto.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// As entidades do desenho livre.
    pub fn entidades(&self) -> Vec<Entidade2D> {
        self.sessao
            .projeto()
            .desenhos()
            .iter()
            .next()
            .map(|(_, d)| d.documento.modelo.clone())
            .unwrap_or_default()
    }

    pub fn linhas(&self) -> Vec<(Ponto2D, Ponto2D)> {
        self.entidades()
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::Linha(l) => Some((ponto(l.inicio.x, l.inicio.y), ponto(l.fim.x, l.fim.y))),
                _ => None,
            })
            .collect()
    }

    /// Quantos passos de desfazer há (um por comando).
    pub fn passos_de_desfazer(&mut self) -> usize {
        let mut n = 0;
        while self.sessao.desfazer().is_some() {
            n += 1;
        }
        for _ in 0..n {
            self.sessao.refazer();
        }
        n
    }
}

pub fn perto(a: Ponto2D, b: Ponto2D) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

/// Um dispositivo wgpu de software, sem janela (o `pollster` não é dependência do `app`: um
/// executor mínimo basta, porque `request_adapter` e `request_device` já voltam prontos).
pub fn dispositivo_de_teste() -> Option<(vista3d::wgpu::Device, vista3d::wgpu::Queue)> {
    use std::future::Future;
    use std::task::{Context, Poll, Waker};
    fn esperar<T>(f: impl Future<Output = T>) -> T {
        let mut f = std::pin::pin!(f);
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
            std::thread::yield_now();
        }
    }
    use vista3d::wgpu as w;
    let instancia = w::Instance::new(w::InstanceDescriptor::new_without_display_handle_from_env());
    let adaptador = esperar(instancia.request_adapter(&w::RequestAdapterOptions {
        power_preference: w::PowerPreference::LowPower,
        ..Default::default()
    }))
    .ok()?;
    esperar(adaptador.request_device(&w::DeviceDescriptor {
        required_limits: w::Limits::downlevel_webgl2_defaults(),
        ..Default::default()
    }))
    .ok()
}

/// O dispositivo de software, ou `None` (o teste avisa e passa). Com `AXIORDOS_EXIGIR_GPU=1` a falta
/// é falha.
pub fn dispositivo_ou_aviso() -> Option<(vista3d::wgpu::Device, vista3d::wgpu::Queue)> {
    let d = dispositivo_de_teste();
    if d.is_none() {
        if std::env::var("AXIORDOS_EXIGIR_GPU").is_ok_and(|v| !v.is_empty() && v != "0") {
            panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
        }
        eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
    }
    d
}
