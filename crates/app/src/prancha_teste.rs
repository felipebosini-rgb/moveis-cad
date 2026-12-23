//! Apoio dos testes e das capturas de tela da aba Prancha (etapa 6C, parte 2): uma "mesa" que
//! conduz a sessão **pelos mesmos eventos que a janela emite**, sem janela e sem GPU.
//!
//! - O mouse chega como a janela o entrega: botão (0, 1, 2), tipo (0 apertou, 1 soltou, 2 moveu),
//!   pixels físicos e modificadores, por [`EstadoDaAbaPrancha::ponteiro`]. Os pontos da mesa são
//!   **mm de papel** (ou do modelo, dentro da vista): a mesa os converte em pixels.
//! - O teclado chega como o Slint o entrega, passa pelo roteamento ([`crate::teclado::rotear`]) com
//!   o foco da prancha e vai para onde ele manda (o campo de texto, aqui um `String`, a sessão ou o
//!   atalho do arquivo).
//! - Os botões dos painéis são os mesmos métodos que os callbacks do Slint chamam.
//!
//! As capturas de tela (`AXIORDOS_TESTE_PRANCHA=...`, só em compilações de teste) montam as
//! pranchas por [`cenario`], que usa só esta mesa: o mesmo caminho de quem usa o mouse e o teclado.

#![cfg_attr(not(test), allow(dead_code))]

use std::time::{Duration, Instant};

use editor::planta::{Ferramenta2D, OpcaoDeVista};
use editor::{Aba, Modificadores, Sessao};
use modelo::{FormatoDaPrancha, Ponto2D};

use crate::prancha_ui::{EstadoDaAbaPrancha, PreparadoDaPrancha};
use crate::teclado::{AtalhoDeArquivo, Destino, EstadoDaTela, EstadoDoCampo, Foco, rotear};

/// O tamanho da área da folha que os testes usam, em pixels (a da janela de 1440x900 menos os
/// painéis: o que as capturas mostram).
pub const TAMANHO: (u32, u32) = (900, 560);

/// A data fixa dos testes (o carimbo tem campo de data automático).
pub const HOJE: &str = "2026-12-07";

pub fn ponto(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

/// A sessão e o estado da aba, juntos, para os testes.
pub struct Banco {
    pub sessao: Sessao,
    pub ui: EstadoDaAbaPrancha,
}

impl Banco {
    pub fn novo(sessao: Sessao) -> Self {
        let mut b = Banco {
            sessao,
            ui: EstadoDaAbaPrancha::novo(None, None),
        };
        b.sessao.abas_mut().selecionar(Aba::Prancha);
        b.ui.ao_abrir_a_aba(&mut b.sessao);
        b
    }

    pub fn mesa(&mut self) -> Mesa<'_> {
        Mesa::nova(&mut self.sessao, &mut self.ui)
    }
}

pub struct Mesa<'a> {
    pub sessao: &'a mut Sessao,
    pub ui: &'a mut EstadoDaAbaPrancha,
    /// O que está escrito no campo de texto da linha de comando.
    pub campo: String,
    /// Os atalhos do arquivo (Ctrl+N, O, S...) que o teclado pediu.
    pub atalhos: Vec<AtalhoDeArquivo>,
    pub tamanho: (u32, u32),
    relogio: Instant,
}

impl<'a> Mesa<'a> {
    pub fn nova(sessao: &'a mut Sessao, ui: &'a mut EstadoDaAbaPrancha) -> Self {
        let mut m = Mesa {
            sessao,
            ui,
            campo: String::new(),
            atalhos: Vec::new(),
            tamanho: TAMANHO,
            relogio: Instant::now(),
        };
        m.quadro();
        m
    }

    /// Um quadro, como a janela o pede a cada mudança.
    pub fn quadro(&mut self) -> PreparadoDaPrancha {
        self.ui.preparar(self.sessao, self.tamanho, 1.0, HOJE)
    }

    // ------------------------------------------------------------------ mouse

    /// O pixel de um ponto (mm de papel; dentro da vista, mm do modelo).
    pub fn px(&mut self, p: Ponto2D) -> (f64, f64) {
        self.quadro();
        let e = self.sessao.prancha();
        match e.dentro() {
            Some(d) => e.papel_para_tela(d.transformacao.para_papel(p)),
            None => e.papel_para_tela(p),
        }
    }

    fn agora(&mut self, avanco_ms: u64) -> Instant {
        self.relogio += Duration::from_millis(avanco_ms);
        self.relogio
    }

    fn evento_px(&mut self, botao: i32, tipo: i32, px: (f64, f64), mods: Modificadores, ms: u64) {
        let agora = self.agora(ms);
        self.ui
            .ponteiro(self.sessao, botao, tipo, px.0, px.1, mods, agora);
    }

    fn evento(&mut self, botao: i32, tipo: i32, p: Ponto2D, mods: Modificadores, ms: u64) {
        let px = self.px(p);
        self.evento_px(botao, tipo, px, mods, ms);
    }

    pub fn mover(&mut self, p: Ponto2D) {
        self.evento(3, 2, p, Modificadores::NENHUM, 20);
    }

    /// Clique esquerdo: o mouse anda até o ponto, aperta e solta (um segundo depois do anterior,
    /// para não virar duplo clique).
    pub fn clicar(&mut self, p: Ponto2D) {
        self.clicar_com(p, Modificadores::NENHUM);
    }

    pub fn clicar_com(&mut self, p: Ponto2D, mods: Modificadores) {
        self.evento(0, 2, p, mods, 1000);
        self.evento(0, 0, p, mods, 10);
        self.evento(0, 1, p, mods, 10);
    }

    pub fn clicar_direito(&mut self, p: Ponto2D) {
        self.evento(2, 2, p, Modificadores::NENHUM, 1000);
        self.evento(2, 0, p, Modificadores::NENHUM, 10);
        self.evento(2, 1, p, Modificadores::NENHUM, 10);
    }

    /// Duplo clique esquerdo: dois cliques com 80 ms entre eles.
    pub fn duplo_clicar(&mut self, p: Ponto2D) {
        let m = Modificadores::NENHUM;
        // O pixel é um só: depois do duplo clique o ponto pode estar em outro sistema (dentro da
        // vista, mm do modelo).
        let px = self.px(p);
        self.evento_px(0, 2, px, m, 1000);
        self.evento_px(0, 0, px, m, 10);
        self.evento_px(0, 1, px, m, 10);
        self.evento_px(0, 0, px, m, 80);
        self.evento_px(0, 1, px, m, 10);
    }

    /// Duplo clique num pixel da área (para quando o ponto está em mm de papel e a mesa está
    /// dentro de uma vista).
    pub fn duplo_clicar_em_px(&mut self, px: (f64, f64)) {
        let m = Modificadores::NENHUM;
        self.evento_px(0, 2, px, m, 1000);
        self.evento_px(0, 0, px, m, 10);
        self.evento_px(0, 1, px, m, 10);
        self.evento_px(0, 0, px, m, 80);
        self.evento_px(0, 1, px, m, 10);
    }

    /// Duplo clique com a mão tremendo: o segundo clique solta alguns pixels adiante.
    pub fn duplo_clicar_tremendo(&mut self, p: Ponto2D, tremor_px: f64) {
        let m = Modificadores::NENHUM;
        let px = self.px(p);
        let fim = (px.0 + tremor_px, px.1 + tremor_px);
        self.evento_px(0, 2, px, m, 1000);
        self.evento_px(0, 0, px, m, 10);
        self.evento_px(0, 1, px, m, 10);
        self.evento_px(0, 0, px, m, 80);
        self.evento_px(0, 2, fim, m, 10);
        self.evento_px(0, 1, fim, m, 10);
    }

    /// Arrasta com o botão esquerdo de `a` até `b`, com passos no meio.
    pub fn arrastar(&mut self, a: Ponto2D, b: Ponto2D) {
        let m = Modificadores::NENHUM;
        let (pa, pb) = (self.px(a), self.px(b));
        self.evento_px(0, 2, pa, m, 1000);
        self.evento_px(0, 0, pa, m, 10);
        for k in 1..=6 {
            let t = f64::from(k) / 6.0;
            let px = (pa.0 + (pb.0 - pa.0) * t, pa.1 + (pb.1 - pa.1) * t);
            self.evento_px(0, 2, px, m, 10);
        }
        self.evento_px(0, 1, pb, m, 10);
    }

    /// A roda do mouse em `(x, y)` (rolagem do Slint: 60 por passo, positiva aproxima).
    pub fn roda(&mut self, delta: f64, x: f64, y: f64) {
        self.ui.roda(self.sessao, delta, x, y);
    }

    // ------------------------------------------------------------------ teclado

    /// Uma tecla como o Slint a entrega. Devolve o destino que o roteamento escolheu.
    pub fn tecla(&mut self, texto: &str, ctrl: bool, shift: bool) -> Destino {
        let campo = EstadoDoCampo {
            vazio: self.campo.is_empty(),
            pedindo_texto: self.sessao.prancha().planta().pedindo_texto(),
        };
        let destino = rotear(
            Foco::Prancha,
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
                if let Some(t) = self.ui.destino(self.sessao, destino, &self.campo) {
                    self.campo = t;
                }
            }
            Destino::Vista3d | Destino::ApagarNaVista | Destino::Ignorada => {}
        }
        destino
    }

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

    pub fn esc(&mut self) {
        self.tecla("\u{1b}", false, false);
    }

    pub fn ctrl(&mut self, letra: &str) {
        self.tecla(letra, true, false);
    }

    pub fn botao(&mut self, f: Ferramenta2D) {
        self.ui.acionar(self.sessao, f);
    }

    // ------------------------------------------------------------------ leitura

    /// As mensagens da linha de comando da prancha (para procurar uma frase).
    pub fn mensagens(&self) -> String {
        self.sessao
            .prancha()
            .planta()
            .linha_de_comando()
            .linhas()
            .iter()
            .map(|l| l.texto.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Quantos passos de desfazer há (para provar "um comando, um passo").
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

    /// Escolhe a vista do seletor da aba Planta (o que "Criar vista" lê).
    pub fn escolher_na_planta(&mut self, opcao: OpcaoDeVista) -> Result<(), String> {
        let movel = crate::planta_ui::movel_selecionado(self.sessao);
        self.sessao
            .planta_com(|p, m| p.escolher_vista(m, opcao, movel))
    }

    /// Cria uma prancha nova no formato `formato` (como o diálogo "+ Nova prancha").
    pub fn nova_prancha(&mut self, nome: &str, formato: FormatoDaPrancha) {
        let i = crate::prancha_ui::indice_do_formato(&formato);
        self.ui.nova_prancha(self.sessao, nome, i);
        self.quadro();
    }

    /// O formato de que se parte no ponto de vista do painel (índice) é o da lista da tela.
    pub fn criar_e_por(
        &mut self,
        opcao: OpcaoDeVista,
        escala: u32,
        onde: Ponto2D,
    ) -> Result<(), String> {
        self.escolher_na_planta(opcao)?;
        self.ui.criar_vista_do_seletor(self.sessao);
        let indice = modelo::ESCALAS_NORMALIZADAS
            .iter()
            .position(|d| *d == escala)
            .ok_or("escala fora da lista")?;
        self.ui.escala_da_vista(self.sessao, indice);
        self.ui.por_na_folha(self.sessao);
        self.clicar(onde);
        Ok(())
    }
}

/// Os cenários das capturas de tela. Cada um parte do projeto aberto e monta a prancha pelos
/// eventos da mesa. Devolve o nome do cenário se ele existe.
pub fn cenario(nome: &str, mesa: &mut Mesa<'_>) -> Result<(), String> {
    match nome {
        "montada" => a3_montada(mesa),
        "janela" => {
            a3_montada(mesa)?;
            // Seleciona a planta (a primeira janela) para mostrar as alças.
            mesa.clicar(ponto(110.0, 185.0));
            Ok(())
        }
        "dentro" => {
            a3_montada(mesa)?;
            dentro_com_cota(mesa)
        }
        "penas" => {
            a3_montada(mesa)?;
            mesa.ui.abrir_penas(mesa.sessao);
            mesa.ui.tabela_duplicar(mesa.sessao, "Marcenaria");
            mesa.ui.escolher_pena(0);
            mesa.ui.editar_penas(mesa.sessao, "1", "1", "", "0,5", "");
            Ok(())
        }
        "exportar" => {
            a3_montada(mesa)?;
            // Uma tabela da empresa que a prancha usa e que depois é apagada: a exportação avisa.
            mesa.ui.abrir_penas(mesa.sessao);
            mesa.ui.tabela_duplicar(mesa.sessao, "Marcenaria");
            mesa.ui.fechar_penas();
            let opcoes = crate::prancha_ui::opcoes_de_tabelas(mesa.sessao, None);
            let i = opcoes
                .iter()
                .position(|(_, n)| n.as_deref() == Some("Marcenaria"))
                .ok_or("a tabela não foi criada")?;
            mesa.ui.tabela_da_prancha(mesa.sessao, i);
            mesa.ui.abrir_penas(mesa.sessao);
            mesa.ui.tabela_apagar(mesa.sessao);
            mesa.ui.fechar_penas();
            mesa.ui.abrir_exportar(mesa.sessao);
            mesa.ui.gerar_exportacao(mesa.sessao);
            Ok(())
        }
        "imprimir" => {
            a3_montada(mesa)?;
            mesa.ui.abrir_imprimir(mesa.sessao);
            Ok(())
        }
        // Etapa 6D (parte 2). O DXF do carimbo vem de `AXIORDOS_TESTE_CARIMBO_DXF` (o de exemplo
        // do briefing); sem a variável, o carimbo de demonstração do `editor`.
        "exportar-dxf" => {
            a3_montada(mesa)?;
            mesa.ui.abrir_exportar_dxf(mesa.sessao);
            mesa.ui.gerar_exportacao(mesa.sessao);
            Ok(())
        }
        "carimbo-importar" => {
            a3_montada(mesa)?;
            importar_carimbo_do_ambiente(mesa)
        }
        "carimbo-empresa" | "carimbo-empresa-zoom" => {
            a3_montada(mesa)?;
            importar_carimbo_do_ambiente(mesa)?;
            mesa.ui.guardar_carimbo_da_empresa(true);
            mesa.ui.aplicar_carimbo_importado(mesa.sessao);
            mesa.ui
                .campo_do_carimbo(mesa.sessao, "DESENHISTA", "Marcelo Souza");
            if nome == "carimbo-empresa-zoom" {
                // Aproxima do carimbo (canto de baixo, à direita da folha) com a roda do mouse e o
                // põe no meio da área (o deslocamento é o do botão do meio).
                let meio_do_carimbo = ponto(325.0, 46.0);
                let (x, y) = mesa.px(meio_do_carimbo);
                mesa.roda(600.0, x, y);
                let (x, y) = mesa.px(meio_do_carimbo);
                let (l, a) = mesa.tamanho;
                mesa.sessao.prancha_com(|e, _| {
                    e.deslocar_px(f64::from(l) / 2.0 - x, f64::from(a) / 2.0 - y);
                });
            }
            Ok(())
        }
        outro => Err(format!("cenário desconhecido: {outro}")),
    }
}

/// Abre a janela de importar carimbo com o DXF de `AXIORDOS_TESTE_CARIMBO_DXF` (ou o de
/// demonstração do `editor`).
fn importar_carimbo_do_ambiente(mesa: &mut Mesa<'_>) -> Result<(), String> {
    let (bytes, nome) =
        match std::env::var_os("AXIORDOS_TESTE_CARIMBO_DXF").filter(|v| !v.is_empty()) {
            Some(c) => {
                let caminho = std::path::PathBuf::from(c);
                let nome = caminho
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let bytes = std::fs::read(&caminho)
                    .map_err(|e| format!("não li {}: {e}", caminho.display()))?;
                (bytes, nome)
            }
            None => (
                editor::exemplo::dxf_do_carimbo_da_empresa(),
                "carimbo-da-empresa.dxf".to_owned(),
            ),
        };
    mesa.ui.importar_carimbo(&bytes, &nome);
    if !mesa.ui.tem_dialogo() {
        return Err("o carimbo não foi importado".to_owned());
    }
    Ok(())
}

/// A prancha A3 da planta (1:50) e da elevação (1:25), montada como a pessoa a monta na tela.
pub fn a3_montada(mesa: &mut Mesa<'_>) -> Result<(), String> {
    mesa.nova_prancha("Cozinha: planta e elevação", FormatoDaPrancha::A3_PAISAGEM);
    mesa.criar_e_por(OpcaoDeVista::Planta, 50, ponto(110.0, 185.0))?;
    mesa.criar_e_por(
        OpcaoDeVista::Elevacao(editor::planta::Cardinal::Sul),
        25,
        ponto(310.0, 185.0),
    )?;
    mesa.quadro();
    Ok(())
}

/// Entra na janela da elevação (duplo clique) e desenha uma cota à mão (CotaLinear), com o mouse:
/// dois pontos e o lugar da linha de cota, em coordenadas do modelo.
pub fn dentro_com_cota(mesa: &mut Mesa<'_>) -> Result<(), String> {
    mesa.duplo_clicar(ponto(310.0, 185.0));
    let Some(d) = mesa.sessao.prancha().dentro() else {
        return Err("o duplo clique não entrou na vista".to_owned());
    };
    let t = d.transformacao;
    let a = t.para_vista(ponto(270.0, 150.0));
    let b = t.para_vista(ponto(350.0, 150.0));
    let c = t.para_vista(ponto(310.0, 165.0));
    mesa.botao(Ferramenta2D::CotaLinear);
    mesa.clicar(a);
    mesa.clicar(b);
    mesa.clicar(c);
    // Aproxima do que foi cotado, com a roda do mouse.
    let (x, y) = mesa.px(c);
    mesa.roda(360.0, x, y);
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use editor::exemplo::projeto_de_exemplo_com_obra;
    use editor::prancha::operacoes::janelas_da_prancha;
    use modelo::{Forma2D, Id, Prancha};

    fn banco() -> Banco {
        Banco::novo(Sessao::com_projeto(projeto_de_exemplo_com_obra()))
    }

    fn id_da_prancha(m: &Mesa<'_>) -> Id<Prancha> {
        m.sessao.prancha().prancha_ativa().expect("prancha aberta")
    }

    fn formas_da_prancha(m: &Mesa<'_>) -> Vec<Forma2D> {
        let id = id_da_prancha(m);
        m.sessao
            .projeto()
            .vista()
            .desenho_da_prancha(id)
            .map(|(_, d)| {
                d.documento
                    .modelo
                    .iter()
                    .chain(d.documento.folhas.iter().flat_map(|f| f.entidades.iter()))
                    .map(|e| e.forma.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn linhas_no_papel(m: &Mesa<'_>) -> usize {
        formas_da_prancha(m)
            .iter()
            .filter(|f| matches!(f, Forma2D::Linha(_)))
            .count()
    }

    fn retangulos(m: &Mesa<'_>) -> Vec<editor::prancha::Retangulo> {
        janelas_da_prancha(m.sessao.projeto(), id_da_prancha(m))
            .iter()
            .map(|j| j.retangulo)
            .collect()
    }

    // ------------------------------------------------------------------ montar a prancha

    #[test]
    fn a_prancha_a3_se_monta_pela_tela_com_planta_1_50_e_elevacao_1_25() {
        let mut b = banco();
        let mut m = b.mesa();
        assert!(
            !m.quadro().paineis.tem_prancha,
            "o projeto de exemplo não tem prancha"
        );
        a3_montada(&mut m).unwrap();
        let q = m.quadro();
        let p = &q.paineis;
        assert!(p.tem_prancha);
        assert_eq!(p.pranchas.len(), 1);
        assert_eq!(p.pranchas[0].info.as_str(), "A3 paisagem · 2 vistas");
        // As duas vistas nomeadas, cada uma com a escala pedida.
        let infos: Vec<String> = p.vistas.iter().map(|v| v.info.to_string()).collect();
        assert!(
            infos.iter().any(|i| i.starts_with("1:50 · Planta")),
            "{infos:?}"
        );
        assert!(
            infos.iter().any(|i| i.starts_with("1:25 · Elevação")),
            "{infos:?}"
        );
        let janelas = janelas_da_prancha(m.sessao.projeto(), id_da_prancha(&m));
        assert_eq!(janelas.len(), 2);
        let escalas: Vec<u32> = janelas
            .iter()
            .filter_map(|j| j.escala.map(|e| e.denominador()))
            .collect();
        assert_eq!(escalas, vec![50, 25]);
        // Cabem na folha A3 e não se sobrepõem.
        let r = retangulos(&m);
        for r in &r {
            assert!(
                r.x0 >= 0.0 && r.y0 >= 0.0 && r.x1 <= 420.0 && r.y1 <= 297.0,
                "{r:?}"
            );
        }
        assert!(r[0].x1 <= r[1].x0 || r[1].x1 <= r[0].x0, "{r:?}");
        // O carimbo automático saiu com o nome do projeto e a data fixa.
        let carimbo: Vec<String> = p
            .carimbo
            .iter()
            .map(|c| format!("{}={}", c.etiqueta, c.valor))
            .collect();
        assert!(
            carimbo.iter().any(|c| c.contains("2026-12-07")),
            "{carimbo:?}"
        );
        assert!(p.carimbo.iter().any(|c| c.automatico) && p.carimbo.iter().any(|c| !c.automatico));
    }

    #[test]
    fn por_a_vista_na_folha_e_um_passo_do_desfazer_por_janela() {
        let mut b = banco();
        let mut m = b.mesa();
        m.nova_prancha("A", FormatoDaPrancha::A3_PAISAGEM);
        let base = m.passos_de_desfazer();
        m.criar_e_por(OpcaoDeVista::Planta, 25, ponto(110.0, 185.0))
            .unwrap();
        // Criar a vista nomeada, mudar a escala (a planta nasce em 1:50) e pôr a janela.
        let depois = m.passos_de_desfazer();
        assert_eq!(depois - base, 3, "vista, escala e janela: um passo cada");
        // Desfazer o último passo tira só a janela.
        m.sessao.desfazer();
        assert!(retangulos(&m).is_empty());
        m.sessao.refazer();
        assert_eq!(retangulos(&m).len(), 1);
    }

    #[test]
    fn a_janela_se_move_e_se_redimensiona_com_o_mouse_e_a_travada_recusa() {
        let mut b = banco();
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        // Seleciona a planta e a arrasta 40 mm para a direita.
        m.clicar(ponto(110.0, 185.0));
        let antes = retangulos(&m)[0];
        m.arrastar(ponto(110.0, 185.0), ponto(150.0, 185.0));
        let depois = retangulos(&m)[0];
        assert!(
            (depois.x0 - antes.x0 - 40.0).abs() < 1.0,
            "{antes:?} -> {depois:?}"
        );
        // Redimensiona pelo canto superior direito (a alça da janela selecionada).
        let canto = ponto(depois.x1, depois.y1);
        m.arrastar(canto, ponto(canto.x + 10.0, canto.y + 10.0));
        let maior = retangulos(&m)[0];
        assert!(
            maior.largura() > depois.largura() + 5.0,
            "{depois:?} -> {maior:?}"
        );
        // Travada, recusa e diz por quê.
        m.ui.travar_janela(m.sessao, true);
        let parada = retangulos(&m)[0];
        m.arrastar(ponto(150.0, 185.0), ponto(100.0, 185.0));
        assert_eq!(retangulos(&m)[0], parada, "a janela travada não anda");
        let q = m.quadro();
        assert!(q.paineis.janela_travada);
        assert!(q.rotulos.aviso.contains("travada"), "{:?}", q.rotulos.aviso);
        // E destravada, anda de novo.
        m.ui.travar_janela(m.sessao, false);
        m.arrastar(ponto(150.0, 185.0), ponto(120.0, 185.0));
        assert_ne!(retangulos(&m)[0], parada);
    }

    // ------------------------------------------------------------------ desenhar na folha

    #[test]
    fn digitar_um_comando_no_papel_usa_mm_de_papel_e_e_um_passo_do_desfazer() {
        let mut b = banco();
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        m.esc();
        let linhas = linhas_no_papel(&m);
        let passos = m.passos_de_desfazer();
        m.digitar("l");
        m.digitar("20,20");
        m.digitar("120,20");
        m.digitar("120,60");
        m.tecla("\n", false, false);
        assert_eq!(linhas_no_papel(&m), linhas + 2, "{}", m.mensagens());
        assert_eq!(
            m.passos_de_desfazer(),
            passos + 1,
            "uma linha de comando, um passo"
        );
        // As coordenadas digitadas valem no papel: a primeira linha vai de (20, 20) a (120, 20) mm.
        let achou = formas_da_prancha(&m).iter().any(|f| match f {
            Forma2D::Linha(l) => {
                (l.inicio.x - 20.0).abs() < 1e-6
                    && (l.fim.x - 120.0).abs() < 1e-6
                    && (l.fim.y - 20.0).abs() < 1e-6
            }
            _ => false,
        });
        assert!(achou, "{:?}", formas_da_prancha(&m));
        // Ctrl+Z, pelo teclado roteado, desfaz o comando inteiro.
        m.ctrl("z");
        assert_eq!(linhas_no_papel(&m), linhas);
    }

    #[test]
    fn o_mouse_desenha_no_papel_e_o_esc_cancela_sem_deixar_rastro() {
        let mut b = banco();
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        m.esc();
        let linhas = linhas_no_papel(&m);
        m.digitar("l");
        m.clicar(ponto(30.0, 30.0));
        m.clicar(ponto(90.0, 30.0));
        m.esc();
        assert_eq!(
            linhas_no_papel(&m),
            linhas,
            "o Esc antes do Enter não confirma"
        );
    }

    #[test]
    fn dentro_da_vista_o_mesmo_comando_usa_o_modelo_e_a_cota_a_mao_fica_na_vista() {
        let mut b = banco();
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        m.duplo_clicar(ponto(310.0, 185.0));
        let d = m.sessao.prancha().dentro().expect("entrou na vista");
        assert_eq!(d.denominador, 25);
        // A linha de comando agora é em mm do modelo: 100 mm de modelo são 4 mm de papel.
        m.digitar("l");
        m.digitar("500,500");
        m.digitar("1500,500");
        m.tecla("\n", false, false);
        let vista = d.vista;
        let (_, desenho) = m
            .sessao
            .projeto()
            .vista()
            .desenho_da_vista(vista)
            .expect("o desenho livre da vista nasceu");
        let linha = desenho
            .documento
            .modelo
            .iter()
            .find_map(|e| match &e.forma {
                Forma2D::Linha(l) => Some(l.clone()),
                _ => None,
            })
            .expect("uma linha na vista");
        assert!(
            (linha.fim.x - linha.inicio.x - 1000.0).abs() < 1e-6,
            "{linha:?}"
        );
        // A cota à mão, por mouse, também fica na vista (e a lista mostra "anotada").
        let t = d.transformacao;
        m.botao(Ferramenta2D::CotaLinear);
        m.clicar(t.para_vista(ponto(270.0, 150.0)));
        m.clicar(t.para_vista(ponto(350.0, 150.0)));
        m.clicar(t.para_vista(ponto(310.0, 165.0)));
        let (_, desenho) = m.sessao.projeto().vista().desenho_da_vista(vista).unwrap();
        assert!(
            desenho
                .documento
                .modelo
                .iter()
                .any(|e| matches!(e.forma, Forma2D::Cota(_))),
            "a cota ficou no desenho da vista"
        );
        let q = m.quadro();
        assert!(
            q.paineis.vistas.iter().any(|v| v.info.contains("anotada")),
            "{:?}",
            q.paineis.vistas
        );
        assert!(q.paineis.dentro_da_vista.contains("1:25"));
        // Esc sai da vista (depois de cancelar qualquer comando).
        m.esc();
        m.esc();
        assert!(m.sessao.prancha().dentro().is_none());
        assert!(m.quadro().paineis.dentro_da_vista.is_empty());
    }

    #[test]
    fn entrar_na_vista_nao_move_a_folha_nem_a_janela_mesmo_com_a_mao_tremendo() {
        let mut b = banco();
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        m.quadro();
        let antes = m.sessao.prancha().papel_para_tela(ponto(0.0, 0.0));
        let escala_antes = m.sessao.prancha().visao_do_papel().escala();
        let retangulos_antes = retangulos(&m);
        m.duplo_clicar_tremendo(ponto(310.0, 185.0), 12.0);
        m.quadro();
        assert!(m.sessao.prancha().dentro().is_some());
        let depois = m.sessao.prancha().papel_para_tela(ponto(0.0, 0.0));
        let escala_depois = m.sessao.prancha().visao_do_papel().escala();
        assert!((antes.0 - depois.0).abs() < 1e-6 && (antes.1 - depois.1).abs() < 1e-6);
        assert!((escala_antes - escala_depois).abs() < 1e-9);
        assert_eq!(retangulos(&m), retangulos_antes, "nenhuma janela andou");
    }

    #[test]
    fn o_botao_direito_confirma_o_comando_como_o_enter() {
        let mut b = banco();
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        m.esc();
        let linhas = linhas_no_papel(&m);
        let passos = m.passos_de_desfazer();
        m.digitar("l");
        m.clicar(ponto(30.0, 30.0));
        m.clicar(ponto(90.0, 30.0));
        m.clicar_direito(ponto(90.0, 30.0));
        assert_eq!(linhas_no_papel(&m), linhas + 1);
        assert_eq!(m.passos_de_desfazer(), passos + 1);
    }

    #[test]
    fn o_cursor_mostra_mm_de_papel_na_folha_e_mm_do_modelo_dentro_da_vista() {
        let mut b = banco();
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        m.mover(ponto(100.0, 100.0));
        let c = m.quadro().rotulos.cursor;
        assert!(c.starts_with("Papel:") && c.contains("100"), "{c}");
        m.duplo_clicar(ponto(310.0, 185.0));
        m.mover(ponto(1000.0, 2000.0));
        let c = m.quadro().rotulos.cursor;
        assert!(c.starts_with("Vista:") && c.contains("1.000"), "{c}");
    }

    #[test]
    fn o_esc_sai_da_vista_e_o_duplo_clique_fora_tambem() {
        let mut b = banco();
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        m.duplo_clicar(ponto(310.0, 185.0));
        assert!(m.sessao.prancha().dentro().is_some());
        m.esc();
        assert!(m.sessao.prancha().dentro().is_none());
        m.duplo_clicar(ponto(310.0, 185.0));
        assert!(m.sessao.prancha().dentro().is_some());
        // Duplo clique fora da janela, no vazio da folha (em mm de papel).
        let fora = m.sessao.prancha().papel_para_tela(ponto(60.0, 40.0));
        m.duplo_clicar_em_px(fora);
        assert!(m.sessao.prancha().dentro().is_none());
    }

    // ------------------------------------------------------------------ painéis

    #[test]
    fn o_carimbo_automatico_e_so_leitura_e_o_livre_se_edita_em_um_passo() {
        let mut b = banco();
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        let q = m.quadro();
        let livre = q
            .paineis
            .carimbo
            .iter()
            .find(|c| !c.automatico)
            .expect("um campo livre")
            .clone();
        let passos = m.passos_de_desfazer();
        m.ui.campo_do_carimbo(m.sessao, livre.etiqueta.as_str(), "Marcenaria Bosini");
        let q = m.quadro();
        let c = q
            .paineis
            .carimbo
            .iter()
            .find(|c| c.etiqueta == livre.etiqueta)
            .unwrap();
        assert_eq!(c.valor.as_str(), "Marcenaria Bosini");
        assert_eq!(m.passos_de_desfazer(), passos + 1);
        // Repetir o mesmo valor não cria passo.
        m.ui.campo_do_carimbo(m.sessao, livre.etiqueta.as_str(), "Marcenaria Bosini");
        assert_eq!(m.passos_de_desfazer(), passos + 1);
    }

    #[test]
    fn criar_renomear_mudar_a_escala_e_apagar_a_vista_pela_lista() {
        let mut b = banco();
        let mut m = b.mesa();
        m.nova_prancha("A", FormatoDaPrancha::A3_PAISAGEM);
        m.escolher_na_planta(OpcaoDeVista::Planta).unwrap();
        m.ui.criar_vista_do_seletor(m.sessao);
        let q = m.quadro();
        assert_eq!(q.paineis.vistas.len(), 1);
        assert!(q.paineis.tem_vista);
        m.ui.renomear_vista(m.sessao, "Planta da cozinha");
        m.ui.escala_da_vista(m.sessao, 3);
        let q = m.quadro();
        assert_eq!(q.paineis.vista_nome, "Planta da cozinha");
        assert_eq!(q.paineis.vista_escala, 3);
        // Nome em branco é recusado, com a mensagem na folha, e o nome de antes fica.
        m.ui.renomear_vista(m.sessao, "   ");
        let q = m.quadro();
        assert!(
            q.rotulos.aviso.contains("em branco"),
            "{:?}",
            q.rotulos.aviso
        );
        assert_eq!(q.paineis.vista_nome, "Planta da cozinha");
        m.escolher_na_planta(OpcaoDeVista::Planta).unwrap();
        m.ui.criar_vista_do_seletor(m.sessao);
        // Apagar a vista a tira da lista.
        m.ui.apagar_vista(m.sessao);
        let q = m.quadro();
        assert_eq!(q.paineis.vistas.len(), 1);
    }

    #[test]
    fn nova_prancha_com_formato_e_a_lista_de_pranchas() {
        let mut b = banco();
        let mut m = b.mesa();
        m.nova_prancha("Planta baixa", FormatoDaPrancha::A3_PAISAGEM);
        m.nova_prancha(
            "Detalhes",
            FormatoDaPrancha::Normalizado {
                serie: modelo::SerieDePapel::A4,
                orientacao: modelo::Orientacao::Retrato,
            },
        );
        let q = m.quadro();
        assert_eq!(q.paineis.pranchas.len(), 2);
        assert_eq!(q.paineis.pranchas[1].info.as_str(), "A4 retrato · 0 vistas");
        assert!(q.paineis.pranchas[1].ativa && !q.paineis.pranchas[0].ativa);
        // Abrir a primeira pela lista.
        m.ui.abrir_prancha(m.sessao, 0);
        assert!(m.quadro().paineis.pranchas[0].ativa);
        // Nome em branco vira "Prancha N".
        m.ui.nova_prancha(m.sessao, "  ", 0);
        let q = m.quadro();
        assert!(
            q.paineis
                .pranchas
                .iter()
                .any(|p| p.nome.starts_with("Prancha "))
        );
    }

    // ------------------------------------------------------------------ exportar e imprimir

    #[test]
    fn exportar_confere_os_avisos_antes_de_gravar_e_grava_o_pdf() {
        let mut b = banco();
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        m.ui.abrir_exportar(m.sessao);
        let q = m.quadro();
        assert!(q.dialogos.exportar && !q.dialogos.exportar_pronto);
        assert_eq!(q.dialogos.exportar_pranchas.len(), 1);
        // Sem nenhuma marcada, recusa.
        m.ui.marcar_todas_para_exportar(false);
        m.ui.gerar_exportacao(m.sessao);
        let q = m.quadro();
        assert!(!q.dialogos.exportar_pronto);
        assert!(q.dialogos.exportar_mensagem.contains("Marque"));
        // Marcada, gera na memória e mostra os avisos.
        m.ui.marcar_todas_para_exportar(true);
        m.ui.gerar_exportacao(m.sessao);
        let q = m.quadro();
        assert!(
            q.dialogos.exportar_pronto,
            "{:?}",
            q.dialogos.exportar_mensagem
        );
        assert!(q.dialogos.exportar_resumo.contains("1 arquivo"));
        // A prancha cujo estilo de penas sumiu avisa que sai com o padrão.
        m.ui.abrir_penas(m.sessao);
        m.ui.tabela_duplicar(m.sessao, "Da obra");
        m.ui.fechar_penas();
        let opcoes = crate::prancha_ui::opcoes_de_tabelas(m.sessao, None);
        let i = opcoes
            .iter()
            .position(|(_, n)| n.as_deref() == Some("Da obra"))
            .unwrap();
        m.ui.tabela_da_prancha(m.sessao, i);
        m.ui.abrir_penas(m.sessao);
        m.ui.tabela_apagar(m.sessao);
        m.ui.fechar_penas();
        m.ui.gerar_exportacao(m.sessao);
        let q = m.quadro();
        assert!(
            q.dialogos
                .exportar_avisos
                .iter()
                .any(|a| a.contains("Da obra") && a.contains("não existe")),
            "{:?}",
            q.dialogos.exportar_avisos
        );
        // Grava no disco: o PDF é um PDF de uma página, e o resultado vai para a mensagem.
        let pasta = std::env::temp_dir().join(format!("axiordos-pdf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let arquivo = pasta.join("A3.pdf");
        let saida = m.ui.saida_gerada_para_teste().expect("gerada");
        assert_eq!(saida.arquivos.len(), 1);
        assert!(saida.arquivos[0].bytes.starts_with(b"%PDF-"));
        crate::saida_disco::gravar_pdf(&arquivo, &saida.arquivos[0].bytes).unwrap();
        m.ui.exportacao_gravada(Ok(vec![arquivo.clone()]), None);
        assert!(m.quadro().dialogos.exportar_mensagem.contains("A3.pdf"));
        // I6: o aviso dos créditos CC BY vai só na mensagem de sucesso; no erro a mensagem é o erro.
        m.ui.exportacao_gravada(Ok(vec![arquivo.clone()]), Some("AVISO-DE-TESTE"));
        // N1: o aviso vem à frente; o caminho do arquivo, depois.
        let mensagem = m.quadro().dialogos.exportar_mensagem;
        assert!(mensagem.starts_with("AVISO-DE-TESTE"), "{mensagem}");
        assert!(mensagem.contains("A3.pdf"), "{mensagem}");
        m.ui.exportacao_gravada(Err("sem permissão".into()), Some("AVISO-DE-TESTE"));
        assert_eq!(m.quadro().dialogos.exportar_mensagem, "sem permissão");
        // Se o PDF é pedido do estado do teste, fica em disco para a conferência a olho.
        if let Some(destino) = std::env::var_os("AXIORDOS_GRAVAR_PDF_EM") {
            std::fs::copy(&arquivo, destino).unwrap();
        }
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn exportar_um_pdf_por_prancha_grava_numa_pasta_sem_sobrescrever() {
        let mut b = banco();
        let mut m = b.mesa();
        m.nova_prancha("Planta", FormatoDaPrancha::A3_PAISAGEM);
        m.criar_e_por(OpcaoDeVista::Planta, 50, ponto(110.0, 185.0))
            .unwrap();
        m.nova_prancha(
            "Detalhes",
            FormatoDaPrancha::Normalizado {
                serie: modelo::SerieDePapel::A4,
                orientacao: modelo::Orientacao::Retrato,
            },
        );
        m.ui.abrir_exportar(m.sessao);
        m.ui.como_sai(true);
        m.ui.gerar_exportacao(m.sessao);
        let saida = m.ui.saida_gerada_para_teste().expect("gerada");
        assert_eq!(saida.arquivos.len(), 2);
        let pasta = std::env::temp_dir().join(format!("axiordos-pdfs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        let primeira = crate::saida_disco::gravar_pdfs_na_pasta(&pasta, &saida.arquivos).unwrap();
        assert_eq!(primeira.len(), 2);
        // Gravar de novo não sobrescreve: nomes "(2)".
        let segunda = crate::saida_disco::gravar_pdfs_na_pasta(&pasta, &saida.arquivos).unwrap();
        assert!(segunda.iter().all(|c| !primeira.contains(c)));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// N1 e N5: a impressão também leva o aviso dos créditos CC BY, à frente do que diz o leitor.
    #[test]
    fn mensagem_da_impressao_leva_o_aviso_antes_do_que_diz_o_leitor() {
        use crate::acervo_tela::AVISO_DE_CREDITO_NA_EXPORTACAO as AVISO;
        use crate::prancha_ui::mensagem_da_impressao;
        let caminho = std::path::Path::new("/tmp/prancha-a3.pdf");
        let com_aviso = mensagem_da_impressao(false, caminho, Some(AVISO));
        assert!(com_aviso.starts_with(AVISO), "{com_aviso}");
        assert!(com_aviso.ends_with("(100%)."), "{com_aviso}");
        assert_eq!(
            mensagem_da_impressao(false, caminho, None),
            "PDF aberto no leitor. Imprima em tamanho real (100%)."
        );
        let sem_leitor = mensagem_da_impressao(true, caminho, Some(AVISO));
        assert!(sem_leitor.starts_with(AVISO), "{sem_leitor}");
        assert!(sem_leitor.contains("prancha-a3.pdf"), "{sem_leitor}");
    }

    #[test]
    fn imprimir_avisa_do_tamanho_real_e_so_abre_o_leitor_ao_confirmar() {
        let mut b = banco();
        let mut m = b.mesa();
        // Sem prancha, não abre o diálogo.
        m.ui.abrir_imprimir(m.sessao);
        assert!(!m.quadro().dialogos.imprimir);
        a3_montada(&mut m).unwrap();
        m.ui.abrir_imprimir(m.sessao);
        let q = m.quadro();
        assert!(q.dialogos.imprimir);
        assert!(
            q.dialogos.imprimir_aviso.contains("100%"),
            "{}",
            q.dialogos.imprimir_aviso
        );
        assert!(q.dialogos.imprimir_aviso.contains("420 x 297"));
        assert!(q.dialogos.imprimir_titulo.contains("A3 paisagem"));
        assert!(m.ui.tem_dialogo());
        // Cancelar fecha e não grava nada.
        m.ui.fechar_imprimir();
        assert!(!m.ui.tem_dialogo());
        assert!(!m.quadro().dialogos.imprimir);
    }

    #[test]
    fn esc_fecha_o_dialogo_do_topo_um_por_vez() {
        let mut b = banco();
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        m.ui.abrir_exportar(m.sessao);
        m.ui.abrir_penas(m.sessao);
        assert!(m.ui.fechar_dialogo_do_topo());
        assert!(m.quadro().dialogos.exportar && !m.quadro().dialogos.penas);
        assert!(m.ui.fechar_dialogo_do_topo());
        assert!(!m.ui.fechar_dialogo_do_topo());
    }

    // ------------------------------------------------------------------ tabelas de penas

    fn adler32(d: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for &x in d {
            a = (a + u32::from(x)) % 65_521;
            b = (b + a) % 65_521;
        }
        (b << 16) | a
    }

    /// Um `.ctb` com o texto dado, num fluxo zlib de blocos "armazenados" (sem compressão).
    fn ctb_de(texto: &str) -> Vec<u8> {
        let mut dados = texto.as_bytes().to_vec();
        dados.push(0);
        let mut corpo = vec![0x78, 0x01];
        let blocos: Vec<&[u8]> = dados.chunks(60_000).collect();
        for (i, b) in blocos.iter().enumerate() {
            corpo.push(u8::from(i + 1 == blocos.len()));
            corpo.extend_from_slice(&(b.len() as u16).to_le_bytes());
            corpo.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
            corpo.extend_from_slice(b);
        }
        corpo.extend_from_slice(&adler32(&dados).to_be_bytes());
        let mut s = b"PIAFILEVERSION_2.0,CTBVER1,compress\r\npmzlibcodec".to_vec();
        s.extend_from_slice(&adler32(&corpo).to_le_bytes());
        s.extend_from_slice(&(dados.len() as u32).to_le_bytes());
        s.extend_from_slice(&(corpo.len() as u32).to_le_bytes());
        s.extend_from_slice(&corpo);
        s
    }

    fn texto_de_ctb(penas: usize) -> String {
        let mut t = String::from(
            "description=\"Da obra\naci_table_available=TRUE\nscale_factor=1.000000\napply_factor=FALSE\ncustom_lineweight_display_units=0\nplot_style{\n",
        );
        for i in 0..penas {
            t.push_str(&format!(
                "{i}{{\nname=\"Color_{i}\nlocalized_name=\"Color_{i}\ndescription=\"\ncolor=-1006632961\nmode_color=-1006632961\ncolor_policy=1\nphysical_pen_number=0\nvirtual_pen_number=0\nscreen=100\nlinepattern_size=0.500000\nlinetype=31\nadaptive_linetype=TRUE\nlineweight=1\nfill_style=73\nend_style=4\njoin_style=5\n}}\n"
            ));
        }
        t.push_str("}\ncustom_lineweight_table{\n0=0.000000\n1=0.350000\n}\n");
        t
    }

    fn arquivo_de_tabelas(nome: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("axiordos-penas-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p.join("tabelas_de_penas.json")
    }

    #[test]
    fn as_tabelas_de_penas_se_criam_duplicam_editam_renomeiam_e_apagam_e_voltam_do_disco() {
        let caminho = arquivo_de_tabelas("ciclo");
        let mut b = banco();
        b.ui.caminho_das_tabelas = Some(caminho.clone());
        let mut m = b.mesa();
        m.ui.abrir_penas(m.sessao);
        // As prontas não se editam: a mensagem manda duplicar.
        m.ui.editar_penas(m.sessao, "1", "1", "", "0,5", "");
        assert!(m.quadro().dialogos.penas_mensagem.contains("pronta"));
        assert!(m.quadro().dialogos.penas_mensagem_e_erro);
        // Duplica a padrão: a cópia é editável.
        m.ui.tabela_duplicar(m.sessao, "Marcenaria");
        let q = m.quadro();
        assert!(q.dialogos.tabela_editavel);
        assert_eq!(q.dialogos.tabela_nome, "Marcenaria");
        assert!(
            !q.dialogos.penas_mensagem_e_erro,
            "{}",
            q.dialogos.penas_mensagem
        );
        // Edita uma faixa de cores de uma vez.
        m.ui.editar_penas(m.sessao, "1", "3", "#112233", "0,7", "80");
        let q = m.quadro();
        assert!(
            !q.dialogos.penas_mensagem_e_erro,
            "{}",
            q.dialogos.penas_mensagem
        );
        assert_eq!(q.dialogos.linhas_das_penas[0].cor.as_str(), "#112233");
        assert_eq!(q.dialogos.linhas_das_penas[2].espessura.as_str(), "0,7 mm");
        assert_eq!(q.dialogos.linhas_das_penas[2].intensidade.as_str(), "80%");
        assert_eq!(q.dialogos.linhas_das_penas[3].cor.as_str(), "#000000");
        // Entradas inválidas são recusadas com o motivo e nada muda.
        for (de, ate, cor, esp, inte) in [
            ("0", "1", "", "0,5", ""),
            ("300", "300", "", "0,5", ""),
            ("x", "", "", "0,5", ""),
            ("1", "1", "azul", "", ""),
            ("1", "1", "", "99", ""),
            ("1", "1", "", "", "150"),
            ("1", "1", "", "", ""),
        ] {
            m.ui.editar_penas(m.sessao, de, ate, cor, esp, inte);
            let q = m.quadro();
            assert!(
                q.dialogos.penas_mensagem_e_erro,
                "{de} {ate} {cor} {esp} {inte}"
            );
            assert_eq!(q.dialogos.linhas_das_penas[0].cor.as_str(), "#112233");
        }
        // Renomeia e descreve.
        m.ui.tabela_renomear(m.sessao, "Marcenaria 2026");
        m.ui.tabela_descrever(m.sessao, "Pena fina nas cotas");
        let q = m.quadro();
        assert_eq!(q.dialogos.tabela_nome, "Marcenaria 2026");
        assert_eq!(q.dialogos.tabela_descricao, "Pena fina nas cotas");
        // Foi para o disco, na hora.
        assert!(caminho.exists(), "{caminho:?}");
        // Outra sessão (o programa aberto de novo) carrega a tabela.
        let mut outra = Sessao::com_projeto(projeto_de_exemplo_com_obra());
        let avisos = crate::tabelas_disco::carregar(&mut outra, Some(&caminho));
        assert!(avisos.is_empty(), "{avisos:?}");
        assert!(outra.prancha().tabelas().existe("Marcenaria 2026"));
        // Apaga.
        m.ui.tabela_apagar(m.sessao);
        assert!(!m.sessao.prancha().tabelas().existe("Marcenaria 2026"));
        let mut depois = Sessao::com_projeto(projeto_de_exemplo_com_obra());
        crate::tabelas_disco::carregar(&mut depois, Some(&caminho));
        assert!(!depois.prancha().tabelas().existe("Marcenaria 2026"));
        let _ = std::fs::remove_dir_all(caminho.parent().unwrap());
    }

    #[test]
    fn a_prancha_escolhe_a_tabela_e_renomear_a_tabela_leva_a_prancha_junto() {
        let caminho = arquivo_de_tabelas("renomear");
        let mut b = banco();
        b.ui.caminho_das_tabelas = Some(caminho.clone());
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        m.ui.abrir_penas(m.sessao);
        m.ui.tabela_duplicar(m.sessao, "Obra X");
        m.ui.fechar_penas();
        let opcoes = crate::prancha_ui::opcoes_de_tabelas(m.sessao, None);
        assert_eq!(opcoes[0].1, None, "a primeira é o padrão do programa");
        let i = opcoes
            .iter()
            .position(|(_, n)| n.as_deref() == Some("Obra X"))
            .unwrap();
        m.ui.tabela_da_prancha(m.sessao, i);
        assert_eq!(m.quadro().paineis.prancha_tabela as usize, i);
        m.ui.abrir_penas(m.sessao);
        m.ui.tabela_renomear(m.sessao, "Obra Y");
        m.ui.fechar_penas();
        let q = m.quadro();
        assert_eq!(
            q.paineis.tabelas_opcoes[q.paineis.prancha_tabela as usize], "Obra Y",
            "a prancha seguiu o novo nome"
        );
        assert!(q.rotulos.aviso.is_empty() || !q.rotulos.aviso.contains("não existe"));
        let _ = std::fs::remove_dir_all(caminho.parent().unwrap());
    }

    #[test]
    fn importar_ctb_mostra_o_relatorio_e_o_arquivo_hostil_e_recusado_sem_mudar_nada() {
        let caminho = arquivo_de_tabelas("ctb");
        let mut b = banco();
        b.ui.caminho_das_tabelas = Some(caminho.clone());
        let mut m = b.mesa();
        m.ui.abrir_penas(m.sessao);
        let antes = m.sessao.prancha().tabelas().linhas().len();
        // Um .ctb com poucas penas: entra, e o relatório diz o que faltou.
        m.ui.importar_ctb(m.sessao, &ctb_de(&texto_de_ctb(10)), "Da obra");
        let q = m.quadro();
        assert!(
            !q.dialogos.penas_mensagem_e_erro,
            "{}",
            q.dialogos.penas_mensagem
        );
        assert_eq!(q.dialogos.tabelas.len(), antes + 1);
        assert_eq!(q.dialogos.tabela_nome, "Da obra");
        assert!(
            q.dialogos.penas_relatorio.iter().any(|l| l.contains("245")),
            "{:?}",
            q.dialogos.penas_relatorio
        );
        assert!(q.dialogos.tabela_editavel);
        // Arquivos hostis: recusados com a mensagem, sem pânico e sem mudar as tabelas.
        let tabelas = m.sessao.prancha().tabelas().linhas();
        let mut gigante = ctb_de(&texto_de_ctb(2));
        gigante[52..56].copy_from_slice(&u32::MAX.to_le_bytes());
        let aninhado = ctb_de(&format!("{}{}", "a{\n".repeat(500), "}\n".repeat(500)));
        let casos: Vec<Vec<u8>> = vec![
            Vec::new(),
            (0..=255u8).cycle().take(5000).collect(),
            b"PIAFILE".to_vec(),
            gigante,
            aninhado,
        ];
        for bytes in casos {
            m.ui.importar_ctb(m.sessao, &bytes, "Hostil");
            let q = m.quadro();
            assert!(q.dialogos.penas_mensagem_e_erro);
            assert!(q.dialogos.penas_relatorio.is_empty());
            assert_eq!(m.sessao.prancha().tabelas().linhas(), tabelas);
        }
        // Falha ao ler o arquivo escolhido: mensagem, sem tabela nova.
        m.ui.falha_de_importacao("Não deu para ler «x.ctb»: negado.".to_owned());
        assert!(m.quadro().dialogos.penas_mensagem.contains("negado"));
        let _ = std::fs::remove_dir_all(caminho.parent().unwrap());
    }

    #[test]
    fn arquivo_de_tabelas_estragado_vira_aviso_e_deixa_uma_copia() {
        let caminho = arquivo_de_tabelas("estragado");
        std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        std::fs::write(&caminho, "isto não é json {{{").unwrap();
        let mut s = Sessao::com_projeto(projeto_de_exemplo_com_obra());
        let avisos = crate::tabelas_disco::carregar(&mut s, Some(&caminho));
        assert!(!avisos.is_empty());
        assert_eq!(s.prancha().tabelas().linhas().len(), 3, "valem as prontas");
        let _ = std::fs::remove_dir_all(caminho.parent().unwrap());
    }

    #[test]
    fn gravacao_de_tabelas_que_falhou_e_tentada_de_novo_sem_nova_edicao_e_ao_fechar() {
        let caminho = arquivo_de_tabelas("nova-tentativa");
        std::fs::create_dir_all(&caminho).unwrap(); // o "arquivo" é uma pasta: gravar falha
        let mut b = banco();
        b.ui.caminho_das_tabelas = Some(caminho.clone());
        let mut m = b.mesa();
        m.ui.abrir_penas(m.sessao);
        m.ui.tabela_nova(m.sessao, "Da obra");
        assert!(
            m.quadro().dialogos.penas_mensagem_e_erro,
            "a primeira falha aparece"
        );
        assert!(m.sessao.prancha().tabelas().alterado(), "ficou por gravar");
        // O disco volta, mas a falha foi agora há pouco: o tique espera o intervalo.
        std::fs::remove_dir_all(&caminho).unwrap();
        m.ui.gravar_tabelas_pendentes(m.sessao, false);
        assert!(
            m.sessao.prancha().tabelas().alterado(),
            "dentro do intervalo, espera"
        );
        assert!(!caminho.exists());
        // Passado o intervalo, o quadro ocioso grava sozinho, sem o usuário editar nada.
        m.ui.ultima_falha_das_tabelas = Some(
            Instant::now()
                - crate::prancha_ui::INTERVALO_DA_NOVA_TENTATIVA
                - Duration::from_secs(1),
        );
        m.ui.gravar_tabelas_pendentes(m.sessao, false);
        assert!(!m.sessao.prancha().tabelas().alterado());
        let mut outra = Sessao::com_projeto(projeto_de_exemplo_com_obra());
        assert!(crate::tabelas_disco::carregar(&mut outra, Some(&caminho)).is_empty());
        assert!(outra.prancha().tabelas().existe("Da obra"));
        // Ao fechar tenta já, sem esperar o intervalo.
        std::fs::remove_file(&caminho).unwrap();
        std::fs::create_dir_all(&caminho).unwrap();
        m.ui.tabela_nova(m.sessao, "Segunda");
        std::fs::remove_dir_all(&caminho).unwrap();
        assert!(m.sessao.prancha().tabelas().alterado());
        m.ui.gravar_tabelas_pendentes(m.sessao, true);
        assert!(!m.sessao.prancha().tabelas().alterado());
        let mut depois = Sessao::com_projeto(projeto_de_exemplo_com_obra());
        crate::tabelas_disco::carregar(&mut depois, Some(&caminho));
        assert!(depois.prancha().tabelas().existe("Segunda"));
        let _ = std::fs::remove_dir_all(caminho.parent().unwrap());
    }

    #[test]
    fn duas_instancias_do_programa_gravam_o_mesmo_arquivo_sem_apagar_as_tabelas_uma_da_outra() {
        let caminho = arquivo_de_tabelas("duas-instancias");
        let mut a = banco();
        a.ui.caminho_das_tabelas = Some(caminho.clone());
        let mut b = banco();
        b.ui.caminho_das_tabelas = Some(caminho.clone());
        // As duas abriram com o arquivo vazio; cada uma cria a sua.
        {
            let m = a.mesa();
            m.ui.abrir_penas(m.sessao);
            m.ui.tabela_nova(m.sessao, "Obra 1");
        }
        {
            let m = b.mesa();
            m.ui.abrir_penas(m.sessao);
            m.ui.tabela_nova(m.sessao, "Obra 2");
        }
        let mut lida = Sessao::com_projeto(projeto_de_exemplo_com_obra());
        assert!(crate::tabelas_disco::carregar(&mut lida, Some(&caminho)).is_empty());
        assert!(
            lida.prancha().tabelas().existe("Obra 1"),
            "a da A não foi apagada"
        );
        assert!(lida.prancha().tabelas().existe("Obra 2"));
        let _ = std::fs::remove_dir_all(caminho.parent().unwrap());
    }

    #[test]
    fn ctb_so_de_arquivo_regular_e_com_limite_de_leitura() {
        use crate::prancha_ui::{MAX_BYTES_DO_CTB, ler_arquivo_do_ctb};
        let pasta = std::env::temp_dir().join(format!("axiordos-ctb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        // Arquivo comum: lê tudo.
        let bom = pasta.join("bom.ctb");
        std::fs::write(&bom, b"PIAFILE").unwrap();
        assert_eq!(ler_arquivo_do_ctb(&bom).unwrap(), b"PIAFILE");
        // Pasta: recusada com mensagem, sem ler.
        let erro = ler_arquivo_do_ctb(&pasta).unwrap_err();
        assert!(erro.contains("não é um arquivo comum"), "{erro}");
        // Não existe: mensagem de leitura.
        assert!(
            ler_arquivo_do_ctb(&pasta.join("nao.ctb"))
                .unwrap_err()
                .contains("Não deu para ler")
        );
        // Maior que o teto: recusado, e a leitura parou no teto (o arquivo esparso não enche a
        // memória com o que passa dele).
        let grande = pasta.join("grande.ctb");
        let f = std::fs::File::create(&grande).unwrap();
        f.set_len(MAX_BYTES_DO_CTB + 4096).unwrap();
        drop(f);
        let erro = ler_arquivo_do_ctb(&grande).unwrap_err();
        assert!(erro.contains("mais de 16 MB"), "{erro}");
        // Exatamente o teto ainda vale.
        let no_teto = pasta.join("teto.ctb");
        let f = std::fs::File::create(&no_teto).unwrap();
        f.set_len(MAX_BYTES_DO_CTB).unwrap();
        drop(f);
        assert_eq!(
            ler_arquivo_do_ctb(&no_teto).unwrap().len() as u64,
            MAX_BYTES_DO_CTB
        );
        // Dispositivo que nunca acaba: recusado antes de abrir (ler `/dev/zero` não terminaria).
        #[cfg(unix)]
        {
            let erro = ler_arquivo_do_ctb(std::path::Path::new("/dev/zero")).unwrap_err();
            assert!(erro.contains("não é um arquivo comum"), "{erro}");
        }
        let _ = std::fs::remove_dir_all(&pasta);
    }

    // ------------------------------------------------------------------ barra e zoom

    #[test]
    fn zoom_100_ajustar_a_tela_e_espessuras() {
        let mut b = banco();
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        m.ui.ajustar_a_tela(m.sessao);
        let q = m.quadro();
        let ajustado = q.paineis.zoom.clone();
        assert!(ajustado.starts_with("Zoom "), "{ajustado}");
        m.ui.zoom_100(m.sessao);
        assert_eq!(m.quadro().paineis.zoom, "Zoom 100%");
        m.ui.ajustar_a_tela(m.sessao);
        assert_eq!(m.quadro().paineis.zoom, ajustado);
        // Duplo clique do meio também ajusta.
        m.ui.zoom_100(m.sessao);
        let agora = Instant::now();
        m.ui.ponteiro(m.sessao, 1, 0, 100.0, 100.0, Modificadores::NENHUM, agora);
        m.ui.ponteiro(m.sessao, 1, 1, 100.0, 100.0, Modificadores::NENHUM, agora);
        m.ui.ponteiro(
            m.sessao,
            1,
            0,
            100.0,
            100.0,
            Modificadores::NENHUM,
            agora + Duration::from_millis(100),
        );
        assert_eq!(m.quadro().paineis.zoom, ajustado);
        // O botão de espessuras liga e desliga.
        assert!(
            !m.quadro().paineis.espessuras,
            "a folha abre com o traço fino"
        );
        m.ui.alternar_espessuras(m.sessao);
        assert!(m.quadro().paineis.espessuras);
        m.ui.alternar_espessuras(m.sessao);
        assert!(!m.quadro().paineis.espessuras);
    }

    #[test]
    fn a_roda_do_mouse_aproxima_no_cursor() {
        let mut b = banco();
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        let antes = m.sessao.prancha().visao_do_papel().escala();
        m.roda(120.0, 450.0, 280.0);
        assert!(m.sessao.prancha().visao_do_papel().escala() < antes);
    }

    // ------------------------------------------------------------------ o quadro vai para a GPU

    #[test]
    fn o_quadro_da_folha_e_desenhado_numa_textura_do_tamanho_da_area() {
        let Some((dispositivo, fila)) = crate::planta_teste::dispositivo_ou_aviso() else {
            return;
        };
        let mut b = banco();
        b.ui.render = Some(vista3d::desenho2d::Renderizador2D::novo(
            &dispositivo,
            &fila,
        ));
        a3_montada(&mut b.mesa()).unwrap();
        let (textura, p) =
            b.ui.desenhar(&mut b.sessao, TAMANHO, 1.0)
                .expect("desenhou");
        assert_eq!((textura.width(), textura.height()), TAMANHO);
        assert_eq!((p.largura, p.altura), TAMANHO);
        assert!(p.paineis.tem_prancha);
        // Sem mudança, não pede quadro novo.
        let versao = b.sessao.versao_do_projeto();
        assert!(!b.ui.precisa_de_quadro(versao, TAMANHO));
        assert!(b.ui.precisa_de_quadro(versao, (TAMANHO.0 + 1, TAMANHO.1)));
        // Aba escondida: solta a GPU.
        assert!(b.ui.area_escondida());
        assert!(!b.ui.area_escondida());
    }

    #[test]
    fn trocar_de_projeto_limpa_a_vista_escolhida_e_os_dialogos() {
        let mut b = banco();
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        m.ui.abrir_exportar(m.sessao);
        assert!(m.ui.tem_dialogo());
        m.ui.projeto_trocou();
        assert!(!m.ui.tem_dialogo());
        assert!(m.ui.vista.is_none());
    }
}
