//! A **luz indireta** do Realista na interface: o botão, o texto de andamento e o relógio que diz
//! quando a câmera parou (a acumulação só roda parada; ver `vista3d::realista::EstadoDaIndireta`).

use std::time::{Duration, Instant};

use slint::ComponentHandle;
use vista3d::realista::{DiagnosticoDaIndireta, EstadoDaIndireta, OrigemDaMedida};
use vista3d::{CameraVista, ModoVista};

use crate::{Estado, Janela};

/// Quanto tempo sem mexer em nada até a câmera valer como parada.
pub const PARADA_APOS: Duration = Duration::from_millis(300);
/// Período do relógio da luz indireta.
pub const TIQUE: Duration = Duration::from_millis(100);

/// O texto do botão da luz indireta. `disponivel`: a placa tem compute e armazenamento.
pub fn texto_do_botao(ligada: bool, disponivel: bool, estado: &EstadoDaIndireta) -> String {
    if !disponivel {
        return "Luz indireta: indisponível".into();
    }
    if !ligada {
        return "Luz indireta: desligada".into();
    }
    match estado {
        EstadoDaIndireta::Desligada | EstadoDaIndireta::EmMovimento => {
            "Luz indireta: ligada".into()
        }
        EstadoDaIndireta::MontandoBvh => "Luz indireta: preparando a cena…".into(),
        // B3: os pipelines compilam numa thread à parte (o FXC do DX12 leva cerca de 8 s); a vista
        // segue na fase A e a janela, sem travar.
        EstadoDaIndireta::CompilandoPipelines => "Luz indireta: preparando a placa…".into(),
        EstadoDaIndireta::Acumulando { amostras, maximo } => {
            format!("Luz indireta: {amostras}/{maximo}")
        }
        EstadoDaIndireta::Completa { amostras } => {
            format!("Luz indireta: {amostras} (completa)")
        }
        EstadoDaIndireta::Indisponivel(motivo) => {
            // O detalhe técnico entre parênteses não cabe no botão; o motivo em si, sim.
            let motivo = motivo.split(" (").next().unwrap_or(motivo);
            if motivo.chars().count() <= MOTIVO_CURTO_MAXIMO {
                format!("Luz indireta: indisponível ({motivo})")
            } else {
                // O motivo completo vai para o terminal (ver [`avisos_novos`]).
                "Luz indireta: indisponível".into()
            }
        }
    }
}

/// O rótulo discreto de diagnóstico (canto da vista, em letra pequena): de onde veio a medida do
/// custo, os ms por passada, as passadas do último quadro e as amostras por segundo. Só aparece com
/// a luz indireta acumulando e depois de a primeira medida existir; vazio nos outros casos.
pub fn texto_do_diagnostico(
    ligada: bool,
    disponivel: bool,
    estado: &EstadoDaIndireta,
    d: &DiagnosticoDaIndireta,
) -> String {
    if !ligada || !disponivel {
        return String::new();
    }
    match estado {
        EstadoDaIndireta::Acumulando { .. } if d.origem != OrigemDaMedida::Nenhuma => d.texto(),
        _ => String::new(),
    }
}

/// De quanto em quanto tempo o diagnóstico vai para o terminal (se a variável de ambiente pede).
pub const INTERVALO_DO_DIAGNOSTICO: Duration = Duration::from_secs(1);
/// A variável de ambiente que liga o diagnóstico no terminal.
pub const VARIAVEL_DO_DIAGNOSTICO: &str = "AXIORDOS_DIAGNOSTICO_INDIRETA";

/// Se o valor da variável de ambiente liga o diagnóstico no terminal: qualquer valor que não seja
/// vazio, `0`, `nao`, `não` ou `false`.
pub fn diagnostico_ligado_por(valor: Option<&str>) -> bool {
    match valor.map(str::trim) {
        None => false,
        Some(v) => !matches!(
            v.to_lowercase().as_str(),
            "" | "0" | "nao" | "não" | "false" | "off"
        ),
    }
}

/// Quando imprimir o diagnóstico no terminal: no máximo uma vez por [`INTERVALO_DO_DIAGNOSTICO`].
#[derive(Debug)]
pub struct DiagnosticoNoTerminal {
    ligado: bool,
    ultima: Option<Instant>,
}

impl DiagnosticoNoTerminal {
    pub fn novo(ligado: bool) -> Self {
        DiagnosticoNoTerminal {
            ligado,
            ultima: None,
        }
    }

    /// Liga pela variável de ambiente `AXIORDOS_DIAGNOSTICO_INDIRETA`.
    pub fn do_ambiente() -> Self {
        Self::novo(diagnostico_ligado_por(
            std::env::var(VARIAVEL_DO_DIAGNOSTICO).ok().as_deref(),
        ))
    }

    /// É hora de imprimir (e registra que imprimiu).
    pub fn deve_imprimir(&mut self, agora: Instant) -> bool {
        if !self.ligado {
            return false;
        }
        let vez = self
            .ultima
            .is_none_or(|u| agora.saturating_duration_since(u) >= INTERVALO_DO_DIAGNOSTICO);
        if vez {
            self.ultima = Some(agora);
        }
        vez
    }
}

/// O motivo de "indisponível" só entra no botão se couber (o botão é estreito).
const MOTIVO_CURTO_MAXIMO: usize = 40;

/// Os avisos de `atuais` que ainda não saíram: devolve só os novos e os registra em `impressos`
/// (cada aviso sai uma vez, mesmo que a lista do renderizador seja refeita e o repita).
pub fn avisos_novos(atuais: &[String], impressos: &mut Vec<String>) -> Vec<String> {
    let mut novos = Vec::new();
    for a in atuais {
        if !impressos.contains(a) {
            impressos.push(a.clone());
            novos.push(a.clone());
        }
    }
    novos
}

/// O que, na vista, conta como "mexeu": a câmera, o tamanho do quadro e a cena. Um redesenho que
/// não muda nada disso (clicar para selecionar, trocar de ferramenta, abrir um painel) **não** tira
/// a vista da imagem composta: sem isso cada clique a levava de volta à fase A por 300 ms (um
/// "pisca" de ~10 % de brilho) e a composta voltava sem a mistura do P2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VistaDoQuadro {
    pub camera: CameraVista,
    pub tamanho: (u32, u32),
    pub versao_da_cena: u64,
}

/// O relógio da câmera parada: a luz indireta só acumula com a câmera parada há [`PARADA_APOS`].
/// O tempo entra como parâmetro (os testes avançam o relógio sem esperar).
#[derive(Debug)]
pub struct RelogioDaParada {
    parada: bool,
    ultimo_movimento: Instant,
    quadro_extra: bool,
    ultima_vista: Option<VistaDoQuadro>,
}

impl RelogioDaParada {
    pub fn novo(agora: Instant) -> Self {
        RelogioDaParada {
            parada: false,
            ultimo_movimento: agora,
            quadro_extra: false,
            ultima_vista: None,
        }
    }

    /// A câmera vale como parada (o que o renderizador recebe).
    #[cfg(test)]
    pub fn parada(&self) -> bool {
        self.parada
    }

    /// O tique pediu um quadro a mais (o da parada) que ainda não foi desenhado.
    pub fn quadro_extra(&self) -> bool {
        self.quadro_extra
    }

    /// Algo que muda a imagem mexeu (as opções do sol, a compatibilidade, o botão): a câmera deixa
    /// de valer como parada e o relógio recomeça.
    pub fn marcar_movimento(&mut self, agora: Instant) {
        self.parada = false;
        self.ultimo_movimento = agora;
    }

    /// Chamado a cada quadro que vai ser desenhado, com a vista dele. Só uma vista diferente da do
    /// quadro anterior conta como movimento. Devolve se a câmera vale como parada **neste** quadro.
    pub fn ao_desenhar(&mut self, vista: VistaDoQuadro, agora: Instant) -> bool {
        if self.ultima_vista != Some(vista) {
            self.marcar_movimento(agora);
        }
        self.ultima_vista = Some(vista);
        self.parada
    }

    /// O quadro foi desenhado: o pedido de quadro extra da parada foi atendido.
    pub fn quadro_desenhado(&mut self) {
        self.quadro_extra = false;
    }

    /// O relógio da interface: dá a câmera por parada depois de [`PARADA_APOS`] sem mexer e pede o
    /// quadro que começa a acumular. Devolve `true` no tique em que a câmera parou.
    pub fn tique(&mut self, agora: Instant) -> bool {
        let parou =
            !self.parada && agora.saturating_duration_since(self.ultimo_movimento) >= PARADA_APOS;
        if parou {
            self.parada = true;
            self.quadro_extra = true;
        }
        parou
    }
}

/// O que mexeu na vista: a câmera deixa de valer como parada e o relógio recomeça.
pub fn marcar_movimento(e: &mut Estado) {
    e.relogio.marcar_movimento(Instant::now());
}

/// O botão: liga e desliga (sem efeito onde a placa não tem compute).
pub fn alternar(app: &Janela, e: &mut Estado) {
    if !e.indireta_disponivel {
        return;
    }
    e.realista.luz_indireta = !e.realista.luz_indireta;
    marcar_movimento(e);
    atualizar_texto(app, e);
}

/// Escreve o texto do botão.
pub fn atualizar_texto(app: &Janela, e: &Estado) {
    let estado = e
        .render
        .as_ref()
        .map_or(EstadoDaIndireta::Desligada, |r| r.estado_da_indireta());
    app.set_realista_indireta(
        texto_do_botao(e.realista.luz_indireta, e.indireta_disponivel, &estado).into(),
    );
    let diagnostico = e
        .render
        .as_ref()
        .map_or_else(DiagnosticoDaIndireta::default, |r| {
            r.diagnostico_da_indireta()
        });
    app.set_realista_diagnostico(
        texto_do_diagnostico(
            e.realista.luz_indireta,
            e.indireta_disponivel,
            &estado,
            &diagnostico,
        )
        .into(),
    );
    let msg_fusivel = e
        .projeto
        .sessao
        .suspeito_do_render_ativo()
        .map(|s| s.mensagem_barra_status())
        .unwrap_or_default();
    app.set_fusivel_mensagem(msg_fusivel.into());
}

/// Processa leituras assíncronas prontas do fusível do render e sincroniza a lista de objetos
/// excluídos da BVH (sem alterar o projeto). Devolve `true` se houve mudança nos suspeitos.
pub fn atualizar_fusivel(app: &Janela, e: &mut Estado) -> bool {
    let leituras = match e.render.as_mut() {
        Some(r) => r.coletar_leituras_fusivel_indireta(),
        None => Vec::new(),
    };
    if leituras.is_empty() {
        return false;
    }
    let cena = e.projeto.sessao.cena();
    let mut houve_novo = false;
    for leitura in leituras {
        let novos = e
            .projeto
            .sessao
            .registrar_leitura_fusivel(&cena, &leitura.contadores);
        if !novos.is_empty() {
            houve_novo = true;
        }
    }
    if houve_novo {
        let excluidos = e.projeto.sessao.ids_vista_excluidos_pelo_fusivel(&cena);
        if let Some(r) = e.render.as_mut() {
            r.definir_objetos_excluidos_indireta(excluidos);
        }
        atualizar_texto(app, e);
    }
    houve_novo
}

/// Botão "Isolar este bloco" na barra de status: coloca o suspeito ativo em quarentena (`B19`)
/// via transação de desfazer/refazer.
pub fn isolar_suspeito(app: &Janela, e: &mut Estado) {
    let Some(objeto) = e
        .projeto
        .sessao
        .suspeito_do_render_ativo()
        .map(|s| s.objeto)
    else {
        return;
    };
    if e.projeto.sessao.isolar_suspeito_do_render(objeto).is_ok() {
        let cena = e.projeto.sessao.cena();
        let excluidos = e.projeto.sessao.ids_vista_excluidos_pelo_fusivel(&cena);
        if let Some(r) = e.render.as_mut() {
            r.definir_objetos_excluidos_indireta(excluidos);
        }
        e.sujo = true;
        atualizar_texto(app, e);
        crate::sincronizar(app, e);
        crate::redesenhar(app, e);
    }
}

/// Botão "Ignorar" na barra de status: volta a renderizar com o bloco e não o sugere de novo
/// nesta sessão.
pub fn ignorar_suspeito(app: &Janela, e: &mut Estado) {
    let Some(objeto) = e
        .projeto
        .sessao
        .suspeito_do_render_ativo()
        .map(|s| s.objeto)
    else {
        return;
    };
    if e.projeto.sessao.ignorar_suspeito_do_render(objeto) {
        let cena = e.projeto.sessao.cena();
        let excluidos = e.projeto.sessao.ids_vista_excluidos_pelo_fusivel(&cena);
        if let Some(r) = e.render.as_mut() {
            r.definir_objetos_excluidos_indireta(excluidos);
        }
        atualizar_texto(app, e);
        crate::redesenhar(app, e);
    }
}

/// O relógio da luz indireta só vale no modo Realista, com a opção ligada e a placa capaz: nos
/// outros modos nada da indireta roda, então a parada da câmera não pede quadro extra nem o texto
/// do botão precisa de atualização a cada tique.
pub fn relogio_ativo(luz_indireta: bool, disponivel: bool, modo: ModoVista) -> bool {
    luz_indireta && disponivel && modo == ModoVista::Realista
}

/// O relógio: dá a câmera por parada depois de [`PARADA_APOS`] sem mexer, pede o quadro que
/// começa a acumular e acompanha a montagem da BVH.
pub fn tique(app: &Janela, e: &mut Estado) {
    if !relogio_ativo(
        e.realista.luz_indireta,
        e.indireta_disponivel,
        e.projeto.sessao.modo_vista(),
    ) {
        return;
    }
    let mudou_fusivel = atualizar_fusivel(app, e);
    let pede = e.render.as_ref().is_some_and(|r| r.pede_novo_quadro());
    let agora = Instant::now();
    let parou = e.relogio.tique(agora);
    atualizar_texto(app, e);
    // No terminal, com `AXIORDOS_DIAGNOSTICO_INDIRETA=1`, uma linha por segundo enquanto acumula.
    if e.diagnostico_no_terminal.deve_imprimir(agora)
        && let Some(r) = e.render.as_ref()
    {
        let texto = texto_do_diagnostico(
            e.realista.luz_indireta,
            e.indireta_disponivel,
            &r.estado_da_indireta(),
            &r.diagnostico_da_indireta(),
        );
        if !texto.is_empty() {
            eprintln!("Luz indireta: {texto}");
        }
    }
    if parou || pede || mudou_fusivel {
        app.window().request_redraw();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn vista(x: f64) -> VistaDoQuadro {
        VistaDoQuadro {
            camera: CameraVista {
                olho: [x, 0.0, 1000.0],
                alvo: [0.0, 1000.0, 1000.0],
                cima: [0.0, 0.0, 1.0],
                projecao: vista3d::Projecao::Perspectiva {
                    campo_de_visao: 60.0,
                },
                perto: 50.0,
                longe: 10_000.0,
            },
            tamanho: (800, 600),
            versao_da_cena: 1,
        }
    }

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn a_camera_so_para_depois_de_300_ms_sem_mexer() {
        let t0 = Instant::now();
        let mut r = RelogioDaParada::novo(t0);
        // O primeiro quadro é movimento (não há vista anterior).
        assert!(!r.ao_desenhar(vista(0.0), t0));
        assert!(!r.tique(t0 + MS(299)));
        assert!(!r.parada() && !r.quadro_extra());
        assert!(r.tique(t0 + MS(300)), "parou no tique dos 300 ms");
        assert!(r.parada() && r.quadro_extra());
        // Só o tique da parada devolve `true`; o seguinte não repete.
        assert!(!r.tique(t0 + MS(400)));
        // O quadro extra some quando é desenhado.
        r.quadro_desenhado();
        assert!(!r.quadro_extra());
    }

    #[test]
    fn mexer_a_camera_o_tamanho_ou_a_cena_volta_a_fase_a_e_recomeca_o_relogio() {
        let t0 = Instant::now();
        let mut r = RelogioDaParada::novo(t0);
        r.ao_desenhar(vista(0.0), t0);
        assert!(r.tique(t0 + MS(300)));
        assert!(
            r.ao_desenhar(vista(0.0), t0 + MS(310)),
            "mesma vista: continua parada"
        );
        // Câmera: sai da parada neste quadro e só volta 300 ms depois do último movimento.
        assert!(!r.ao_desenhar(vista(50.0), t0 + MS(400)));
        assert!(!r.tique(t0 + MS(600)));
        assert!(r.tique(t0 + MS(700)));
        // Tamanho.
        let mut v = vista(50.0);
        v.tamanho = (801, 600);
        assert!(!r.ao_desenhar(v, t0 + MS(800)));
        assert!(r.tique(t0 + MS(1100)));
        // Cena.
        v.versao_da_cena = 2;
        assert!(!r.ao_desenhar(v, t0 + MS(1200)));
        assert!(r.tique(t0 + MS(1500)));
    }

    #[test]
    fn um_redesenho_sem_mudar_a_vista_nao_derruba_a_camera_parada() {
        // M1: clicar para selecionar, trocar de ferramenta ou abrir um painel redesenham sem mexer
        // na vista; a imagem composta fica (sem voltar 300 ms à fase A).
        let t0 = Instant::now();
        let mut r = RelogioDaParada::novo(t0);
        r.ao_desenhar(vista(0.0), t0);
        assert!(r.tique(t0 + MS(300)));
        r.quadro_desenhado();
        for i in 1..=5 {
            assert!(
                r.ao_desenhar(vista(0.0), t0 + MS(300 + 20 * i)),
                "redesenho {i}"
            );
            assert!(r.parada());
        }
        // E não pede quadro extra de novo: já estava parada.
        assert!(!r.tique(t0 + MS(500)));
        assert!(!r.quadro_extra());
    }

    #[test]
    fn mudar_as_opcoes_marca_movimento_mesmo_com_a_mesma_vista() {
        // O botão, a hora do sol, o norte e a compatibilidade mudam a imagem sem mexer na vista.
        let t0 = Instant::now();
        let mut r = RelogioDaParada::novo(t0);
        r.ao_desenhar(vista(0.0), t0);
        assert!(r.tique(t0 + MS(300)));
        r.marcar_movimento(t0 + MS(350));
        assert!(!r.parada());
        assert!(!r.ao_desenhar(vista(0.0), t0 + MS(360)));
        assert!(!r.tique(t0 + MS(600)));
        assert!(r.tique(t0 + MS(650)));
    }

    #[test]
    fn o_estado_inicial_do_app_tem_a_luz_indireta_ligada_e_sem_compute_o_botao_diz_indisponivel() {
        // M8: o app começa com `OpcoesRealista::default()`, que liga a luz indireta.
        let ligada = vista3d::realista::OpcoesRealista::default().luz_indireta;
        assert!(ligada);
        assert_eq!(
            texto_do_botao(ligada, true, &EstadoDaIndireta::Desligada),
            "Luz indireta: ligada"
        );
        // Sem compute (ou no modo compatível) o botão não afirma "ligada" e o relógio não faz nada.
        let sem_compute = EstadoDaIndireta::Indisponivel("a placa não tem compute".into());
        assert_eq!(
            texto_do_botao(ligada, false, &sem_compute),
            "Luz indireta: indisponível"
        );
        assert_eq!(
            texto_do_diagnostico(
                ligada,
                false,
                &sem_compute,
                &DiagnosticoDaIndireta::default()
            ),
            ""
        );
    }

    #[test]
    fn o_relogio_da_indireta_so_corre_no_modo_realista_com_a_opcao_ligada_e_a_placa_capaz() {
        // Revisão do PR 65, A2: com o padrão ligado, os modos que não são o Realista não pedem quadro
        // extra a cada parada de câmera nem atualizam o texto a cada tique.
        let todos = [
            ModoVista::Sombreado,
            ModoVista::SombreadoComArestas,
            ModoVista::RaioX,
            ModoVista::SoArestas,
            ModoVista::Maquete {
                variante: Default::default(),
            },
            ModoVista::Realista,
        ];
        for modo in todos {
            assert_eq!(
                relogio_ativo(true, true, modo),
                modo == ModoVista::Realista,
                "{modo:?}"
            );
            // Opção desligada ou placa sem compute: o relógio não corre em modo nenhum.
            assert!(!relogio_ativo(false, true, modo), "{modo:?}");
            assert!(!relogio_ativo(true, false, modo), "{modo:?}");
        }
    }

    #[test]
    fn o_texto_do_botao_acompanha_o_estado() {
        let acumulando = EstadoDaIndireta::Acumulando {
            amostras: 128,
            maximo: 1024,
        };
        assert_eq!(
            texto_do_botao(true, false, &acumulando),
            "Luz indireta: indisponível"
        );
        assert_eq!(
            texto_do_botao(false, true, &acumulando),
            "Luz indireta: desligada"
        );
        assert_eq!(
            texto_do_botao(true, true, &acumulando),
            "Luz indireta: 128/1024"
        );
        assert_eq!(
            texto_do_botao(true, true, &EstadoDaIndireta::EmMovimento),
            "Luz indireta: ligada"
        );
        assert_eq!(
            texto_do_botao(true, true, &EstadoDaIndireta::MontandoBvh),
            "Luz indireta: preparando a cena…"
        );
        assert_eq!(
            texto_do_botao(true, true, &EstadoDaIndireta::CompilandoPipelines),
            "Luz indireta: preparando a placa…"
        );
        assert_eq!(
            texto_do_botao(true, true, &EstadoDaIndireta::Completa { amostras: 1024 }),
            "Luz indireta: 1024 (completa)"
        );
        // O motivo aparece sem o detalhe entre parênteses; o comprido fica só no terminal.
        assert_eq!(
            texto_do_botao(
                true,
                true,
                &EstadoDaIndireta::Indisponivel("o modo de compatibilidade está ligado".into())
            ),
            "Luz indireta: indisponível (o modo de compatibilidade está ligado)"
        );
        assert_eq!(
            texto_do_botao(
                true,
                true,
                &EstadoDaIndireta::Indisponivel(
                    "a placa não tem compute (ou os limites dela são pequenos demais)".into()
                )
            ),
            "Luz indireta: indisponível (a placa não tem compute)"
        );
        assert_eq!(
            texto_do_botao(
                true,
                true,
                &EstadoDaIndireta::Indisponivel(
                    "um motivo comprido demais para caber num botão tão estreito".into()
                )
            ),
            "Luz indireta: indisponível"
        );
    }

    #[test]
    fn o_rotulo_de_diagnostico_so_aparece_acumulando_e_com_medida() {
        let medido = DiagnosticoDaIndireta {
            origem: OrigemDaMedida::Timestamp,
            ms_por_passada: Some(3.25),
            passadas_no_quadro: 8,
            amostras_por_segundo: Some(480.0),
            parede_ms: Some(16.7),
            faixas_por_passada: 1,
        };
        let acumulando = EstadoDaIndireta::Acumulando {
            amostras: 128,
            maximo: 1024,
        };
        assert_eq!(
            texto_do_diagnostico(true, true, &acumulando, &medido),
            "GPU 3,25 ms por passada (timestamp), 8 passadas no quadro, 480 amostras/s"
        );
        // Sem medida ainda, desligada, indisponível na placa, ou fora da acumulação: vazio.
        let sem_medida = DiagnosticoDaIndireta::default();
        assert_eq!(
            texto_do_diagnostico(true, true, &acumulando, &sem_medida),
            ""
        );
        assert_eq!(texto_do_diagnostico(false, true, &acumulando, &medido), "");
        assert_eq!(texto_do_diagnostico(true, false, &acumulando, &medido), "");
        for estado in [
            EstadoDaIndireta::Completa { amostras: 1024 },
            EstadoDaIndireta::EmMovimento,
            EstadoDaIndireta::MontandoBvh,
            EstadoDaIndireta::CompilandoPipelines,
            EstadoDaIndireta::Desligada,
        ] {
            assert_eq!(texto_do_diagnostico(true, true, &estado, &medido), "");
        }
        // Sem timestamp o texto diz que é um limite.
        let parede = DiagnosticoDaIndireta {
            origem: OrigemDaMedida::Parede,
            ms_por_passada: Some(5.0),
            passadas_no_quadro: 6,
            amostras_por_segundo: Some(180.0),
            parede_ms: Some(33.0),
            faixas_por_passada: 1,
        };
        assert_eq!(
            texto_do_diagnostico(true, true, &acumulando, &parede),
            "até 5,0 ms por passada (parede), 6 passadas no quadro, 180 amostras/s"
        );
    }

    #[test]
    fn o_diagnostico_no_terminal_so_liga_pela_variavel_e_sai_uma_vez_por_segundo() {
        assert!(!diagnostico_ligado_por(None));
        for v in ["", "0", " 0 ", "nao", "Não", "false", "OFF"] {
            assert!(!diagnostico_ligado_por(Some(v)), "{v:?}");
        }
        for v in ["1", "sim", "true", "x"] {
            assert!(diagnostico_ligado_por(Some(v)), "{v:?}");
        }
        let t0 = Instant::now();
        let mut desligado = DiagnosticoNoTerminal::novo(false);
        assert!(!desligado.deve_imprimir(t0));
        let mut d = DiagnosticoNoTerminal::novo(true);
        assert!(d.deve_imprimir(t0), "a primeira vez imprime");
        assert!(!d.deve_imprimir(t0 + MS(100)));
        assert!(!d.deve_imprimir(t0 + MS(999)));
        assert!(d.deve_imprimir(t0 + MS(1000)));
        assert!(!d.deve_imprimir(t0 + MS(1500)));
        assert!(d.deve_imprimir(t0 + MS(2000)));
    }

    #[test]
    fn cada_aviso_do_realista_sai_uma_vez() {
        let mut impressos = Vec::new();
        let a = "A luz indireta não está disponível: x.".to_string();
        let b = "A cena tem 1100 luzes; só as 1024 mais intensas iluminam.".to_string();
        assert_eq!(avisos_novos(&[], &mut impressos), Vec::<String>::new());
        assert_eq!(
            avisos_novos(std::slice::from_ref(&a), &mut impressos),
            vec![a.clone()]
        );
        // O mesmo aviso, quadro após quadro: nada novo.
        assert!(avisos_novos(std::slice::from_ref(&a), &mut impressos).is_empty());
        // Um novo ao lado do velho: só o novo.
        assert_eq!(
            avisos_novos(&[a.clone(), b.clone()], &mut impressos),
            vec![b.clone()]
        );
        // A lista foi limpa e refeita: continua sem repetir.
        assert!(avisos_novos(&[], &mut impressos).is_empty());
        assert!(avisos_novos(&[b, a], &mut impressos).is_empty());
    }
}
