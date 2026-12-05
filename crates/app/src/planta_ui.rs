//! A aba **Planta** do programa (etapa 5D-1): liga a lógica do `editor::planta` ao renderizador 2D
//! do `vista3d` e ao Slint.
//!
//! O que mora aqui:
//!
//! - [`EstadoDaPlanta`]: o renderizador 2D (criado quando o Slint entrega o dispositivo wgpu), o
//!   conversor do `Quadro` em primitivas, a escolha da vista inicial por projeto e o relógio do
//!   duplo clique do botão do meio.
//! - Os **rótulos** da barra de baixo: a escala (`1:19`) e as coordenadas do cursor.
//! - A **entrada**: o ponteiro e a roda chegam em pixels físicos e vão para a [`Sessao`]
//!   (`Sessao::planta_com`): botão do meio desloca, roda dá zoom no cursor, duplo clique do meio
//!   enquadra tudo (o esquema de mouse da configuração decide). O clique de desenho e a linha de
//!   comando na tela ficam para a 5D-2; os quatro eventos (movido, apertado, solto, roda) já
//!   passam pela sessão.
//! - O **seletor** de vista (planta, elevação N/S/L/O, corte, detalhe do móvel, desenho livre).
//!
//! Tudo o que decide (sem janela e sem GPU) é função das estruturas daqui e do `editor`, e tem
//! teste; o que toca a GPU é uma chamada só ([`EstadoDaPlanta::desenhar`]).

use std::time::{Duration, Instant};

use editor::planta::desenho2d::{ConversorDeQuadro, OpcoesDoDesenho, PIXELS_POR_MM};
use editor::planta::{BotaoDoMouse, OpcaoDeVista};
use editor::{Item, Modificadores, Sessao};
use modelo::{Id, Movel, Ponto2D};
use vista3d::desenho2d::{Cena2D, Janela2D, Renderizador2D};

use crate::formato;

/// Tempo máximo entre dois cliques do botão do meio para valer como duplo clique.
pub const DUPLO_CLIQUE: Duration = Duration::from_millis(400);
/// Pixels de rolagem do Slint por passo de roda (uma "marca" da roda vale 60 px no Slint).
pub const PIXELS_POR_PASSO: f64 = 60.0;

/// O botão do Slint (0 esquerdo, 1 meio, 2 direito) no botão do editor.
pub fn botao_do_slint(botao: i32) -> Option<BotaoDoMouse> {
    match botao {
        0 => Some(BotaoDoMouse::Esquerdo),
        1 => Some(BotaoDoMouse::Meio),
        2 => Some(BotaoDoMouse::Direito),
        _ => None,
    }
}

/// Os passos de zoom de uma rolagem do Slint (positiva aproxima), de -5 a 5.
pub fn passos_da_roda(delta: f64) -> f64 {
    if delta.is_finite() {
        (delta / PIXELS_POR_PASSO).clamp(-5.0, 5.0)
    } else {
        0.0
    }
}

/// O rótulo da escala: `1:19` (a escala de impressão que o zoom de agora daria a 96 dpi), ou
/// `5:1` quando se amplia. `unidades_por_pixel` é da vista (pixels físicos, mm do desenho);
/// `escala_da_tela`, os pixels físicos por pixel lógico.
pub fn rotulo_da_escala(unidades_por_pixel: f64, escala_da_tela: f64) -> String {
    let k = if escala_da_tela.is_finite() && escala_da_tela > 0.0 {
        escala_da_tela
    } else {
        1.0
    };
    if !(unidades_por_pixel.is_finite() && unidades_por_pixel > 0.0) {
        return "Escala –".to_owned();
    }
    // Milímetros do desenho por pixel lógico, e quantos pixels lógicos cabem num mm de papel.
    let n = unidades_por_pixel * k * PIXELS_POR_MM;
    if n >= 1.0 {
        format!("Escala 1:{}", formato::mm(n.round()))
    } else {
        format!("Escala {}:1", formato::mm(1.0 / n))
    }
}

/// As coordenadas do cursor para a barra de baixo (mm, no jeito brasileiro).
pub fn rotulo_do_cursor(cursor: Option<Ponto2D>) -> String {
    match cursor {
        Some(c) if c.x.is_finite() && c.y.is_finite() => {
            format!("X {}   Y {}  mm", formato::mm(c.x), formato::mm(c.y))
        }
        _ => String::new(),
    }
}

/// O que a janela mostra da planta além da imagem.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rotulos {
    /// A posição da opção do seletor (índice de [`OpcaoDeVista::TODAS`]).
    pub opcao: i32,
    pub escala: String,
    pub cursor: String,
    pub aviso: String,
}

/// Um quadro pronto para o renderizador.
pub struct Preparado {
    pub cena: Cena2D,
    pub janela: Janela2D,
    pub largura: u32,
    pub altura: u32,
    pub rotulos: Rotulos,
}

/// O estado da aba Planta.
#[derive(Default)]
pub struct EstadoDaPlanta {
    /// O renderizador 2D, criado quando o Slint entrega o dispositivo (e solto ao desfazer).
    pub render: Option<Renderizador2D>,
    conversor: ConversorDeQuadro,
    /// A planta precisa de um quadro novo (mouse, roda, seletor, redimensionamento).
    pub suja: bool,
    /// O contador de trocas de projeto com que a vista inicial foi escolhida.
    vista_inicial_em: Option<u64>,
    /// A versão do projeto do último quadro (a mudança do modelo pede quadro novo).
    versao_do_ultimo: Option<u64>,
    /// O último tamanho desenhado.
    tamanho: Option<(u32, u32)>,
    ultimo_meio: Option<Instant>,
    /// O aviso da última escolha do seletor (parede que falta, móvel que falta...).
    aviso: String,
    /// Uma vista pedida de fora para depois da vista inicial (o gancho de captura de tela).
    vista_pedida: Option<i32>,
}

impl EstadoDaPlanta {
    /// Precisa desenhar um quadro agora? (`versao`: o contador de mudanças do projeto;
    /// `tamanho`: o da área em pixels.)
    pub fn precisa_de_quadro(&self, versao: u64, tamanho: (u32, u32)) -> bool {
        self.suja
            || self.tamanho != Some(tamanho)
            || self.versao_do_ultimo != Some(versao)
            || self.vista_inicial_em.is_none()
    }

    /// Pede uma opção do seletor para logo depois da vista inicial do projeto (a planta). Só o
    /// gancho de teste de tela (`AXIORDOS_TESTE_PLANTA_VISTA`) usa.
    pub fn pedir_vista_inicial(&mut self, indice: i32) {
        self.vista_pedida = Some(indice);
    }

    /// Escolhe uma opção do seletor. O erro (em português) vai para o aviso da tela.
    pub fn escolher_vista(&mut self, sessao: &mut Sessao, indice: i32) {
        let Some(opcao) = OpcaoDeVista::do_indice(indice) else {
            return;
        };
        let movel = movel_selecionado(sessao);
        let r = sessao.planta_com(|p, m| p.escolher_vista(m, opcao, movel));
        self.aviso = r.err().unwrap_or_default();
        self.suja = true;
    }

    /// Enquadra tudo (botão "Enquadrar tudo" e duplo clique do botão do meio).
    pub fn enquadrar_tudo(&mut self, sessao: &mut Sessao) {
        sessao.planta_com(|p, m| p.enquadrar_tudo(m));
        self.suja = true;
    }

    /// Um evento do ponteiro (`tipo`: 0 apertou, 1 soltou, 2 moveu; outro: cancelado), em pixels
    /// físicos. Devolve `true` se a tela precisa de um quadro novo.
    #[allow(clippy::too_many_arguments)]
    pub fn ponteiro(
        &mut self,
        sessao: &mut Sessao,
        botao: i32,
        tipo: i32,
        x: f64,
        y: f64,
        mods: Modificadores,
        agora: Instant,
    ) -> bool {
        if !(x.is_finite() && y.is_finite()) {
            return false;
        }
        let px = (x, y);
        match (tipo, botao_do_slint(botao)) {
            (0, Some(b)) => {
                if b == BotaoDoMouse::Meio {
                    let duplo = self
                        .ultimo_meio
                        .is_some_and(|t| agora.duration_since(t) < DUPLO_CLIQUE);
                    self.ultimo_meio = if duplo { None } else { Some(agora) };
                    if duplo {
                        sessao.planta_com(|p, m| p.duplo_clique_do_meio(m));
                    }
                }
                sessao.planta_com(|p, m| p.botao_baixo(m, px, b, mods));
            }
            (1, Some(b)) => sessao.planta_com(|p, m| p.botao_cima(m, px, b, mods)),
            (2, _) => sessao.planta_com(|p, m| p.mover_mouse(m, px, mods)),
            _ => return false,
        }
        self.suja = true;
        true
    }

    /// A roda do mouse (`delta`: rolagem do Slint em pixels; positiva aproxima), em `(x, y)`.
    pub fn roda(&mut self, sessao: &mut Sessao, delta: f64, x: f64, y: f64) -> bool {
        let passos = passos_da_roda(delta);
        if passos == 0.0 || !(x.is_finite() && y.is_finite()) {
            return false;
        }
        sessao.planta_com(|p, m| p.roda(m, passos, (x, y)));
        self.suja = true;
        true
    }

    /// Prepara o quadro: dá o tamanho à planta, escolhe a vista inicial se o projeto é novo (a
    /// **planta** do nível, enquadrada), monta o `Quadro` e o converte. Sem GPU.
    pub fn preparar(
        &mut self,
        sessao: &mut Sessao,
        trocas_de_projeto: u64,
        tamanho: (u32, u32),
        escala_da_tela: f64,
    ) -> Preparado {
        let (largura, altura) = (tamanho.0.max(1), tamanho.1.max(1));
        let movel = movel_selecionado(sessao);
        let inicial = self.vista_inicial_em != Some(trocas_de_projeto);
        let pedida = if inicial {
            self.vista_pedida.take().and_then(OpcaoDeVista::do_indice)
        } else {
            None
        };
        let r = sessao.planta_com(|p, m| {
            p.definir_tamanho(f64::from(largura), f64::from(altura));
            let r = if inicial {
                p.escolher_vista(m, OpcaoDeVista::Planta, movel)
                    .and_then(|()| match pedida {
                        Some(o) => p.escolher_vista(m, o, movel),
                        None => Ok(()),
                    })
            } else {
                Ok(())
            };
            (r, p.quadro(m))
        });
        let (resultado, quadro) = r;
        if inicial {
            self.vista_inicial_em = Some(trocas_de_projeto);
            self.aviso = resultado.err().unwrap_or_default();
        }
        let opcoes = OpcoesDoDesenho {
            escala_da_tela,
            ..OpcoesDoDesenho::default()
        };
        let (cena, janela) = self.conversor.converter(&quadro, &opcoes);
        let aviso = if self.aviso.is_empty() {
            quadro.avisos.first().cloned().unwrap_or_default()
        } else {
            self.aviso.clone()
        };
        let rotulos = Rotulos {
            opcao: OpcaoDeVista::de(&sessao.planta().que_mostrar()).indice() as i32,
            escala: rotulo_da_escala(quadro.visao.escala(), escala_da_tela),
            cursor: rotulo_do_cursor(quadro.cursor),
            aviso,
        };
        self.suja = false;
        self.tamanho = Some((largura, altura));
        self.versao_do_ultimo = Some(sessao.versao_do_projeto());
        Preparado {
            cena,
            janela,
            largura,
            altura,
            rotulos,
        }
    }

    /// Prepara o quadro e o desenha na textura do renderizador (`None` se ele ainda não existe).
    pub fn desenhar(
        &mut self,
        sessao: &mut Sessao,
        trocas_de_projeto: u64,
        tamanho: (u32, u32),
        escala_da_tela: f64,
    ) -> Option<(vista3d::wgpu::Texture, Rotulos)> {
        self.render.as_ref()?;
        let p = self.preparar(sessao, trocas_de_projeto, tamanho, escala_da_tela);
        let render = self.render.as_mut()?;
        let textura = render.desenhar(&p.cena, &p.janela, p.largura, p.altura);
        Some((textura, p.rotulos))
    }
}

/// O móvel selecionado no 3D, se há (o detalhe do móvel começa por ele).
fn movel_selecionado(sessao: &Sessao) -> Option<Id<Movel>> {
    sessao.selecao().itens().find_map(|i| match i {
        Item::Movel(m) => Some(m),
        _ => None,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use editor::exemplo::projeto_de_exemplo_com_obra;
    use editor::planta::QueMostrar;

    fn sessao() -> Sessao {
        Sessao::com_projeto(projeto_de_exemplo_com_obra())
    }

    fn sem_mods() -> Modificadores {
        Modificadores::NENHUM
    }

    #[test]
    fn os_botoes_e_a_roda_do_slint() {
        assert_eq!(botao_do_slint(0), Some(BotaoDoMouse::Esquerdo));
        assert_eq!(botao_do_slint(1), Some(BotaoDoMouse::Meio));
        assert_eq!(botao_do_slint(2), Some(BotaoDoMouse::Direito));
        assert_eq!(botao_do_slint(3), None);
        assert_eq!(passos_da_roda(60.0), 1.0);
        assert_eq!(passos_da_roda(-30.0), -0.5);
        assert_eq!(passos_da_roda(1e9), 5.0);
        assert_eq!(passos_da_roda(f64::NAN), 0.0);
    }

    #[test]
    fn o_rotulo_da_escala() {
        // 5 mm por pixel lógico: 1 mm de papel são 3,78 pixels: 1:19.
        assert_eq!(rotulo_da_escala(5.0, 1.0), "Escala 1:19");
        // A 200% da tela, os mesmos 5 mm por pixel físico são 10 por lógico: 1:38.
        assert_eq!(rotulo_da_escala(5.0, 2.0), "Escala 1:38");
        assert_eq!(rotulo_da_escala(100.0, 1.0), "Escala 1:378");
        assert_eq!(rotulo_da_escala(300.0, 1.0), "Escala 1:1.134");
        // Ampliando: N:1.
        assert_eq!(rotulo_da_escala(0.05, 1.0), "Escala 5,3:1");
        assert_eq!(rotulo_da_escala(f64::NAN, 1.0), "Escala –");
        assert_eq!(rotulo_da_escala(0.0, 1.0), "Escala –");
        // Escala da tela inválida vale 1.
        assert_eq!(rotulo_da_escala(5.0, 0.0), "Escala 1:19");
    }

    #[test]
    fn o_rotulo_do_cursor_e_brasileiro() {
        assert_eq!(rotulo_do_cursor(None), "");
        assert_eq!(
            rotulo_do_cursor(Some(Ponto2D::novo(1234.56, -987.0))),
            "X 1.234,6   Y -987  mm"
        );
        assert_eq!(
            rotulo_do_cursor(Some(Ponto2D::novo(f64::NAN, 0.0))),
            "",
            "coordenada inválida não vira texto"
        );
    }

    #[test]
    fn o_primeiro_quadro_escolhe_a_planta_e_enquadra() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        assert!(e.precisa_de_quadro(0, (1000, 700)));
        let p = e.preparar(&mut s, 0, (1000, 700), 1.0);
        assert_eq!((p.largura, p.altura), (1000, 700));
        assert!(matches!(s.planta().que_mostrar(), QueMostrar::Planta(_)));
        assert_eq!(p.rotulos.opcao, 0, "Planta é a primeira opção");
        assert!(p.rotulos.escala.starts_with("Escala 1:"), "{:?}", p.rotulos);
        assert_eq!(p.rotulos.cursor, "", "ainda sem mouse");
        // A vista gerada saiu e tem primitivas.
        assert!(p.cena.estatica.iter().any(|c| !c.segmentos.is_empty()));
        // A planta enquadrada cabe na área: a escala mudou do padrão (5 mm por pixel).
        let v = s.planta().visao();
        assert!((v.escala() - 5.0).abs() > 1e-6);
        // Pronto: sem mudança, não precisa de quadro de novo.
        assert!(!e.precisa_de_quadro(s.versao_do_projeto(), (1000, 700)));
        // Outro tamanho pede quadro; o projeto novo (outra troca) escolhe a vista de novo.
        assert!(e.precisa_de_quadro(s.versao_do_projeto(), (900, 700)));
    }

    #[test]
    fn mudar_o_tamanho_da_area_nao_muda_a_vista_mas_muda_o_alvo() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let a = e.preparar(&mut s, 0, (1000, 700), 1.0);
        let escala = s.planta().visao().escala();
        let b = e.preparar(&mut s, 0, (600, 400), 1.0);
        assert_eq!((b.largura, b.altura), (600, 400));
        assert_eq!(s.planta().visao().escala(), escala, "só o tamanho muda");
        assert_eq!(s.planta().visao().tamanho(), (600.0, 400.0));
        // A cena estática é a mesma (a geração não mudou).
        assert_eq!(a.cena.geracao, b.cena.geracao);
        // Tamanho zero não quebra: vira 1 x 1.
        let c = e.preparar(&mut s, 0, (0, 0), 1.0);
        assert_eq!((c.largura, c.altura), (1, 1));
    }

    #[test]
    fn o_seletor_troca_a_vista_enquadra_e_avisa_quando_nao_da() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        for (i, o) in OpcaoDeVista::TODAS.iter().enumerate() {
            e.escolher_vista(&mut s, i as i32);
            let p = e.preparar(&mut s, 0, (1000, 700), 1.0);
            assert_eq!(OpcaoDeVista::de(&s.planta().que_mostrar()), *o);
            assert_eq!(p.rotulos.opcao, i as i32);
            if *o != OpcaoDeVista::DesenhoLivre {
                assert!(
                    p.cena.estatica.iter().any(|c| !c.segmentos.is_empty()),
                    "{o:?} sem conteúdo"
                );
            }
            assert_eq!(p.rotulos.aviso, "", "{o:?}: {:?}", p.rotulos.aviso);
        }
        // Índice fora da lista: ignorado.
        e.escolher_vista(&mut s, 99);
        assert_eq!(
            OpcaoDeVista::de(&s.planta().que_mostrar()),
            OpcaoDeVista::DesenhoLivre
        );
        // Projeto sem paredes: a elevação não existe, a vista fica e o aviso diz por quê.
        let mut vazia = Sessao::com_projeto(modelo::Projeto::novo("vazio"));
        let mut e2 = EstadoDaPlanta::default();
        let _ = e2.preparar(&mut vazia, 0, (800, 600), 1.0);
        e2.escolher_vista(&mut vazia, 1);
        let p = e2.preparar(&mut vazia, 0, (800, 600), 1.0);
        assert!(
            p.rotulos.aviso.contains("elevação"),
            "{:?}",
            p.rotulos.aviso
        );
        assert_eq!(p.rotulos.opcao, 0, "continua na planta");
    }

    #[test]
    fn botao_do_meio_desloca_roda_da_zoom_no_cursor_e_duplo_clique_enquadra() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        let t0 = Instant::now();
        let enquadrada = *s.planta().visao();
        // Zoom: a roda para cima aproxima, no cursor (o ponto sob o mouse fica parado).
        let cursor = (300.0, 200.0);
        let sob = s.planta().visao().para_desenho(cursor);
        assert!(e.roda(&mut s, 120.0, cursor.0, cursor.1));
        let v = *s.planta().visao();
        assert!(v.escala() < enquadrada.escala(), "aproximou");
        let depois = v.para_desenho(cursor);
        assert!((sob.x - depois.x).abs() < 1e-6 && (sob.y - depois.y).abs() < 1e-6);
        assert!(!e.roda(&mut s, f64::NAN, 1.0, 1.0));
        assert!(!e.roda(&mut s, 0.0, 1.0, 1.0));
        // Pan: botão do meio apertado, o mouse anda 40 px para a direita: o desenho vai junto.
        let antes = *s.planta().visao();
        let ponto = antes.para_desenho((500.0, 350.0));
        assert!(e.ponteiro(&mut s, 1, 0, 500.0, 350.0, sem_mods(), t0));
        assert!(e.ponteiro(&mut s, 1, 2, 540.0, 350.0, sem_mods(), t0));
        assert!(e.ponteiro(&mut s, 1, 1, 540.0, 350.0, sem_mods(), t0));
        let t = s.planta().visao().para_tela(ponto);
        assert!(
            (t.0 - 540.0).abs() < 1e-6 && (t.1 - 350.0).abs() < 1e-6,
            "{t:?}"
        );
        // Duplo clique do meio (dois apertos em menos de 400 ms): enquadra tudo.
        let alvo = {
            let mut m = Sessao::com_projeto(projeto_de_exemplo_com_obra());
            let mut e2 = EstadoDaPlanta::default();
            let _ = e2.preparar(&mut m, 0, (1000, 700), 1.0);
            *m.planta().visao()
        };
        let seg = Duration::from_secs;
        assert!(e.ponteiro(&mut s, 1, 0, 500.0, 350.0, sem_mods(), t0 + seg(5)));
        assert!(e.ponteiro(&mut s, 1, 1, 500.0, 350.0, sem_mods(), t0 + seg(5)));
        assert_ne!(s.planta().visao().escala(), alvo.escala());
        assert!(e.ponteiro(
            &mut s,
            1,
            0,
            500.0,
            350.0,
            sem_mods(),
            t0 + seg(5) + Duration::from_millis(150)
        ));
        let v = *s.planta().visao();
        assert!((v.escala() - alvo.escala()).abs() < 1e-9, "enquadrou");
        assert!((v.centro.x - alvo.centro.x).abs() < 1e-6);
        // Dois apertos lentos não são duplo clique.
        let _ = e.roda(&mut s, 200.0, 10.0, 10.0);
        let antes = *s.planta().visao();
        assert!(e.ponteiro(&mut s, 1, 1, 0.0, 0.0, sem_mods(), t0));
        assert!(e.ponteiro(&mut s, 1, 0, 500.0, 350.0, sem_mods(), t0 + seg(20)));
        assert!(e.ponteiro(&mut s, 1, 0, 500.0, 350.0, sem_mods(), t0 + seg(30)));
        assert_eq!(s.planta().visao().escala(), antes.escala());
    }

    #[test]
    fn o_cursor_aparece_no_rotulo_depois_do_mouse_andar() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        assert!(e.ponteiro(&mut s, 3, 2, 500.0, 350.0, sem_mods(), Instant::now()));
        let p = e.preparar(&mut s, 0, (1000, 700), 1.0);
        let c = s.planta().visao().para_desenho((500.0, 350.0));
        assert_eq!(p.rotulos.cursor, rotulo_do_cursor(Some(c)));
        assert!(p.rotulos.cursor.starts_with("X "), "{}", p.rotulos.cursor);
    }

    #[test]
    fn entradas_invalidas_sao_ignoradas() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        let antes = *s.planta().visao();
        assert!(!e.ponteiro(&mut s, 0, 2, f64::NAN, 1.0, sem_mods(), Instant::now()));
        assert!(!e.ponteiro(&mut s, 0, 9, 1.0, 1.0, sem_mods(), Instant::now()));
        assert!(!e.ponteiro(&mut s, 7, 0, 1.0, 1.0, sem_mods(), Instant::now()));
        assert_eq!(*s.planta().visao(), antes);
    }

    #[test]
    fn a_vista_pedida_de_fora_vale_depois_da_inicial_uma_vez_so() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        e.pedir_vista_inicial(5);
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        assert_eq!(
            OpcaoDeVista::de(&s.planta().que_mostrar()),
            OpcaoDeVista::Corte
        );
        // Outro projeto: volta à planta (o pedido já foi gasto).
        let _ = e.preparar(&mut s, 1, (1000, 700), 1.0);
        assert_eq!(
            OpcaoDeVista::de(&s.planta().que_mostrar()),
            OpcaoDeVista::Planta
        );
    }

    #[test]
    fn projeto_novo_escolhe_a_planta_de_novo() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        e.escolher_vista(&mut s, 7);
        assert_eq!(
            OpcaoDeVista::de(&s.planta().que_mostrar()),
            OpcaoDeVista::DesenhoLivre
        );
        // Mesma troca de projeto: a escolha da pessoa fica.
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        assert_eq!(
            OpcaoDeVista::de(&s.planta().que_mostrar()),
            OpcaoDeVista::DesenhoLivre
        );
        // Outro projeto (troca 1): volta à planta, enquadrada.
        let _ = e.preparar(&mut s, 1, (1000, 700), 1.0);
        assert_eq!(
            OpcaoDeVista::de(&s.planta().que_mostrar()),
            OpcaoDeVista::Planta
        );
    }
}
