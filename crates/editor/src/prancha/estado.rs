//! O estado da aba Prancha (etapa 6C): prancha ativa, ferramenta, janela selecionada, mover e
//! redimensionar a janela com o mouse, zoom e deslocamento em mm de papel, e entrar e sair de uma
//! vista para desenhar nela.
//!
//! Veja o módulo [`prancha`](super) para o mapa geral. Tudo aqui é lógica sem tela: a tela
//! repassa o mouse e o teclado, pede [`EstadoDaPrancha::montar`] (o que desenhar) e
//! [`EstadoDaPrancha::quadro`] (o que desenhar por cima), e as operações gravam no projeto pelo
//! [`Mundo`] da sessão (um passo de desfazer cada).

use std::sync::Arc;

use cad2d::penas::{TabelaDePenas, TabelaResolvida, resolver_tabela};
use cad2d::prancha::{
    CacheDeVistas, DestinoDoCampo, EstadoDaVista, ExibicaoDaPrancha, IdentidadeDoProjeto,
    OpcoesDaPrancha, PacoteDoCarimbo, VersaoDoModelo, estado_e_documentos_da_vista, montar_prancha,
};
use cad2d::vistas::LimitesDaVista;
use modelo::{
    DefinicaoDeVista, Entidade2D, FormatoDaPrancha, Id, Movel, Ponto2D, Prancha, Projeto,
};

use super::carimbo_empresa::{ArquivosDoCarimbo, CarimboDaEmpresa};
use super::janela::{
    Canto, Retangulo, TransformacaoDaVista, alca_em, mover as mover_retangulo,
    redimensionar as redimensionar_retangulo,
};
use super::operacoes::{self, InfoDaJanela, folha_aberta, lugar_da_janela};
use super::saida::{
    ComoSai, Impressao, PedidoDeExportacao, Quais, SaidaDeDxfs, SaidaDePdfs, gerar_dxfs,
    gerar_pdfs, preparar_impressao,
};
use super::tabelas::GerenciadorDeTabelas;
use crate::mouse::Modificadores;
use crate::planta::{
    AlvoDaEdicao, BotaoDoMouse, Ferramenta2D, Mundo, Planta, Quadro, TeclaDeComando, Visao,
};

/// Pixels por milímetro de papel a 100% (96 dpi): a escala do botão "100%".
pub const PIXELS_POR_MM_A_100: f64 = 96.0 / 25.4;
/// A tolerância, em pixels, para acertar uma alça de canto da janela.
pub const TOLERANCIA_DA_ALCA_PX: f64 = 7.0;
/// O quanto o mouse precisa andar, em pixels, para o clique numa janela virar arrasto.
const LIMIAR_DE_ARRASTO_PX: f64 = 3.0;

/// A ferramenta da aba (o que o clique esquerdo faz quando nenhum comando de desenho está
/// ativo). Cota, Texto e as demais ferramentas da etapa 5 são comandos da [`Planta`]
/// ([`EstadoDaPrancha::acionar`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FerramentaDaPrancha {
    /// Seleciona, move e redimensiona janelas; seleciona o que se desenhou no papel.
    Selecionar,
    /// O próximo clique na folha põe uma janela que mostra esta vista.
    ColocarVista(Id<DefinicaoDeVista>),
}

/// A prancha montada para desenhar: a exibição, a tabela de penas da prancha (com o aviso se ela
/// não existe) e a versão do projeto de que saiu.
#[derive(Clone, Debug)]
pub struct MontadaDaPrancha {
    pub prancha: Id<Prancha>,
    pub exibicao: ExibicaoDaPrancha,
    pub tabela: TabelaResolvida,
    pub versao: u64,
}

#[derive(Clone, Debug, PartialEq)]
struct ChaveDaMontada {
    prancha: Id<Prancha>,
    versao: u64,
    hoje: String,
    tabelas: u64,
    pedidas: Vec<Id<Entidade2D>>,
}

/// Uma alça de canto da janela selecionada (em mm de papel).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlcaDaJanela {
    pub canto: Canto,
    pub ponto: Ponto2D,
    /// O cursor está sobre ela.
    pub quente: bool,
}

/// Dentro de uma vista (como o MSPACE do AutoCAD): os comandos desenham nas coordenadas dela.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DentroDaVista {
    pub janela: Id<Entidade2D>,
    pub vista: Id<DefinicaoDeVista>,
    pub denominador: u32,
    /// Vista para papel.
    pub transformacao: TransformacaoDaVista,
}

#[derive(Clone, Copy, Debug)]
enum Gesto {
    Nenhum,
    Mover {
        janela: Id<Entidade2D>,
        /// O ponto do papel onde o mouse pegou, menos o centro da janela.
        pegada: Ponto2D,
        original: Retangulo,
        atual: Retangulo,
        inicio_px: (f64, f64),
        andou: bool,
    },
    Redimensionar {
        janela: Id<Entidade2D>,
        canto: Canto,
        original: Retangulo,
        atual: Retangulo,
    },
}

/// O que a tela desenha por cima da prancha montada, a cada quadro.
#[derive(Clone, Debug)]
pub struct QuadroDaPrancha {
    /// O quadro da [`Planta`] reaproveitada: seleção, alças, prévia do comando, marcador de
    /// captura, caixa de seleção, campos da entrada dinâmica. As coordenadas são as do **alvo**
    /// (mm de papel; ou mm do modelo da vista quando `dentro` é `Some`: converta com
    /// `dentro.transformacao.para_papel`).
    pub planta: Quadro,
    /// A visão em mm de papel (centro, mm por pixel, tamanho em pixels).
    pub visao: Visao,
    pub dentro: Option<DentroDaVista>,
    /// Largura e altura da folha, em mm.
    pub papel: (f64, f64),
    /// As janelas de vista da folha, na ordem (a última fica por cima).
    pub janelas: Vec<InfoDaJanela>,
    pub janela_selecionada: Option<Id<Entidade2D>>,
    /// As quatro alças da janela selecionada (vazio se travada, ou se a janela some do quadro).
    pub alcas: Vec<AlcaDaJanela>,
    /// O retângulo da janela **durante** o arrasto (a prévia); a janela só muda ao soltar.
    pub retangulo_em_gesto: Option<(Id<Entidade2D>, Retangulo)>,
    pub ferramenta: FerramentaDaPrancha,
    pub espessuras_visiveis: bool,
    /// A última mensagem (recusa ou aviso) para a barra de status.
    pub mensagem: String,
}

/// O estado da aba Prancha. Mora na [`Sessao`](crate::Sessao).
pub struct EstadoDaPrancha {
    planta: Planta,
    prancha: Option<Id<Prancha>>,
    ferramenta: FerramentaDaPrancha,
    janela: Option<Id<Entidade2D>>,
    dentro: Option<DentroDaVista>,
    gesto: Gesto,
    gesto_proprio: bool,
    colocando: bool,
    cache: CacheDeVistas,
    identidade: IdentidadeDoProjeto,
    espessuras: bool,
    montada: Option<(ChaveDaMontada, Arc<MontadaDaPrancha>)>,
    tabelas: GerenciadorDeTabelas,
    versao_das_tabelas: u64,
    /// O carimbo da empresa (as pranchas novas nascem com ele) e se falta gravá-lo (ou apagá-lo)
    /// no disco.
    carimbo_da_empresa: Option<CarimboDaEmpresa>,
    carimbo_da_empresa_alterado: bool,
    mensagem: String,
    hoje: String,
    ultima_versao: u64,
    ultimo_px: Option<(f64, f64)>,
    sequencia_de_impressao: u64,
    /// O fator de escala da janela do sistema (1,5 = 150%). A visão da prancha é em pixels
    /// **físicos**; "100%" são 96 dpi **lógicos**, ou seja, 96 x este fator pixels por polegada.
    fator_da_tela: f64,
    /// As renomeações de tabela desta sessão que levaram pranchas junto: `(antiga, nova, pranchas)`.
    /// Desfazer e refazer o passo das pranchas faz a tabela acompanhar ([`Self::acompanhar_renomeacoes`]).
    renomeacoes: Vec<RenomeacaoDeTabela>,
}

/// Uma renomeação de tabela da empresa que mudou o nome em pranchas (um passo do desfazer).
#[derive(Clone, Debug)]
struct RenomeacaoDeTabela {
    antiga: String,
    nova: String,
    pranchas: Vec<Id<Prancha>>,
}

/// Quantas renomeações a sessão lembra (as mais velhas saem).
const MAX_RENOMEACOES_LEMBRADAS: usize = 50;

impl Default for EstadoDaPrancha {
    fn default() -> Self {
        Self::novo()
    }
}

impl EstadoDaPrancha {
    /// O estado de uma sessão nova: sem prancha aberta, com uma identidade de projeto própria para
    /// o cache de vistas (um cache por sessão).
    pub fn novo() -> Self {
        let mut planta = Planta::nova();
        planta.recomecar_dizendo_onde_esta("Prancha");
        EstadoDaPrancha {
            planta,
            prancha: None,
            ferramenta: FerramentaDaPrancha::Selecionar,
            janela: None,
            dentro: None,
            gesto: Gesto::Nenhum,
            gesto_proprio: false,
            colocando: false,
            cache: CacheDeVistas::novo(),
            identidade: IdentidadeDoProjeto::nova(),
            espessuras: false,
            montada: None,
            tabelas: GerenciadorDeTabelas::novo(),
            versao_das_tabelas: 0,
            carimbo_da_empresa: None,
            carimbo_da_empresa_alterado: false,
            mensagem: String::new(),
            hoje: String::new(),
            ultima_versao: u64::MAX,
            ultimo_px: None,
            sequencia_de_impressao: 0,
            fator_da_tela: 1.0,
            renomeacoes: Vec::new(),
        }
    }

    // ------------------------------------------------------------------ leitura

    /// A [`Planta`] reaproveitada para desenhar no papel e nas vistas: a linha de comando, os
    /// modos (ortogonal, captura...), o histórico dos comandos e o pedido de agora.
    pub fn planta(&self) -> &Planta {
        &self.planta
    }

    pub fn planta_mut(&mut self) -> &mut Planta {
        &mut self.planta
    }

    pub fn prancha_ativa(&self) -> Option<Id<Prancha>> {
        self.prancha
    }

    pub fn ferramenta(&self) -> FerramentaDaPrancha {
        self.ferramenta
    }

    pub fn janela_selecionada(&self) -> Option<Id<Entidade2D>> {
        self.janela
    }

    /// Em que vista se está desenhando, se estiver.
    pub fn dentro(&self) -> Option<DentroDaVista> {
        self.dentro
    }

    pub fn mensagem(&self) -> &str {
        &self.mensagem
    }

    /// A espessura de impressão é mostrada na tela (como o LWT do AutoCAD)?
    pub fn espessuras_visiveis(&self) -> bool {
        self.espessuras
    }

    pub fn definir_espessuras_visiveis(&mut self, ligado: bool) {
        self.espessuras = ligado;
    }

    /// Liga ou desliga a espessura na tela; devolve o estado novo.
    pub fn alternar_espessuras(&mut self) -> bool {
        self.espessuras = !self.espessuras;
        self.espessuras
    }

    /// A espessura, em mm de papel, com que a tela desenha o traço `p`: a da pena da tabela da
    /// prancha quando "mostrar espessuras" está ligado, `None` (fio de cabelo, 1 pixel) quando
    /// desligado ou quando a pena torna o traço invisível.
    pub fn espessura_na_tela_mm(
        &self,
        tabela: &TabelaDePenas,
        p: &cad2d::exibicao::Primitiva,
    ) -> Option<f64> {
        if !self.espessuras {
            return None;
        }
        let t = tabela.aplicar(p.cor, p.espessura);
        t.visivel().then_some(t.espessura_mm)
    }

    /// A data de hoje (`AAAA-MM-DD`) para o carimbo que não tem data de emissão. O programa
    /// informa (o modelo não tem relógio).
    pub fn definir_hoje(&mut self, hoje: &str) {
        self.hoje = hoje.to_owned();
    }

    pub fn hoje(&self) -> &str {
        &self.hoje
    }

    /// A identidade do projeto no cache de vistas.
    pub fn identidade(&self) -> IdentidadeDoProjeto {
        self.identidade
    }

    /// O cache de vistas (para as medidas e os testes).
    pub fn cache(&self) -> &CacheDeVistas {
        &self.cache
    }

    // ------------------------------------------------------------------ sincronia

    fn versao_efetiva(mundo: &Mundo<'_>) -> u64 {
        mundo.versao + mundo.aplicados.len() as u64
    }

    fn versao_do_modelo(&self, mundo: &Mundo<'_>) -> VersaoDoModelo {
        VersaoDoModelo::nova(self.identidade, Self::versao_efetiva(mundo))
    }

    /// Põe o estado em dia com o projeto: o que mudou por fora (desfazer pela barra, pelo 3D, uma
    /// operação feita direto) é reconhecido; a janela selecionada que sumiu deixa de estar; a vista
    /// em que se estava, apagada ou com a janela mudada, é largada. Chamado no começo de cada
    /// método que recebe o [`Mundo`].
    pub fn sincronizar(&mut self, mundo: &Mundo<'_>) {
        let v = Self::versao_efetiva(mundo);
        if v != self.ultima_versao {
            self.ultima_versao = v;
            self.planta.modelo_mudou();
            self.acompanhar_renomeacoes(mundo);
        }
        let Some(prancha) = self.prancha else { return };
        if mundo.projeto.obter(prancha).is_none() {
            self.largar_prancha();
            self.mensagem = "A prancha deixou de existir.".to_owned();
            return;
        }
        if let Some(j) = self.janela
            && lugar_da_janela(mundo.projeto, prancha, j).is_err()
        {
            self.janela = None;
            self.gesto = Gesto::Nenhum;
        }
        if let Some(d) = self.dentro {
            let ainda = lugar_da_janela(mundo.projeto, prancha, d.janela)
                .ok()
                .filter(|(_, j)| j.vista == Some(d.vista))
                .and_then(|(_, j)| {
                    let def = mundo.projeto.obter(d.vista)?;
                    let den = def.escala.denominador();
                    TransformacaoDaVista::da_janela(&j, den).map(|t| (t, den))
                });
            match ainda {
                Some((t, den)) => {
                    let mudou = den != d.denominador;
                    self.dentro = Some(DentroDaVista {
                        denominador: den,
                        transformacao: t,
                        ..d
                    });
                    if mudou {
                        self.planta.definir_alvo(AlvoDaEdicao::Vista {
                            vista: d.vista,
                            denominador: den,
                        });
                    }
                }
                None => {
                    self.sair_da_vista(mundo);
                    self.mensagem = "A janela ou a vista mudou: saí da vista.".to_owned();
                }
            }
        }
        // O alvo do papel acompanha o desenho da prancha: se o desenho sumiu (um desfazer pela
        // barra) a tela não pode ficar apontando para ele, e os comandos cairiam no vazio sem
        // mensagem. Refaz o alvo; sem desenho, larga a prancha com a mensagem.
        if self.dentro.is_none() && self.prancha == Some(prancha) {
            match Self::alvo_do_papel(mundo.projeto, prancha) {
                Some(alvo) => self.planta.definir_alvo(alvo),
                None => {
                    self.largar_prancha();
                    self.mensagem =
                        "A prancha ficou sem desenho (um passo foi desfeito): voltei ao modelo."
                            .to_owned();
                }
            }
        }
    }

    /// Desfazer o passo "Renomear tabela de penas" devolve às pranchas o nome antigo; sem isto a
    /// tabela (que fica fora do desfazer) continuaria com o nome novo e as pranchas ficariam
    /// apontando para uma tabela que não existe. Aqui a tabela **acompanha** o passo, olhando só o
    /// estado: as pranchas da renomeação com o nome antigo (desfeito) e a tabela ainda com o nome
    /// novo voltam ao nome antigo; com o nome novo (refeito) e a tabela com o antigo, vão ao novo.
    /// O desfazer é em pilha, então nenhum passo posterior usa o nome novo quando este é desfeito.
    fn acompanhar_renomeacoes(&mut self, mundo: &Mundo<'_>) {
        if self.renomeacoes.is_empty() {
            return;
        }
        let nome_de = |id: Id<Prancha>| {
            mundo
                .projeto
                .obter(id)
                .and_then(|p| p.tabela_de_penas.clone())
        };
        let usa = |r: &RenomeacaoDeTabela, nome: &str| {
            r.pranchas
                .iter()
                .any(|&id| nome_de(id).is_some_and(|t| modelo::mesmo_nome(t.trim(), nome.trim())))
        };
        let mut a_fazer: Vec<(String, String)> = Vec::new();
        for r in &self.renomeacoes {
            let (antiga_existe, nova_existe) =
                (self.tabelas.existe(&r.antiga), self.tabelas.existe(&r.nova));
            if usa(r, &r.antiga) && !usa(r, &r.nova) && nova_existe && !antiga_existe {
                a_fazer.push((r.nova.clone(), r.antiga.clone()));
            } else if usa(r, &r.nova) && !usa(r, &r.antiga) && antiga_existe && !nova_existe {
                a_fazer.push((r.antiga.clone(), r.nova.clone()));
            }
        }
        for (de, para) in a_fazer {
            if self.tabelas.renomear(&de, &para).is_ok() {
                self.versao_das_tabelas += 1;
            }
        }
    }

    fn largar_prancha(&mut self) {
        self.prancha = None;
        self.janela = None;
        self.dentro = None;
        self.gesto = Gesto::Nenhum;
        self.montada = None;
        self.planta.definir_alvo(AlvoDaEdicao::Livre);
    }

    // ------------------------------------------------------------------ prancha ativa

    /// Abre a prancha (ou, com `None`, fecha a aba). Cria o desenho da prancha, se faltar, num
    /// passo de desfazer, e enquadra a folha.
    pub fn ativar(
        &mut self,
        mundo: &mut Mundo<'_>,
        prancha: Option<Id<Prancha>>,
    ) -> Result<(), String> {
        self.sincronizar(mundo);
        if let Some(d) = self.dentro {
            let _ = d;
            self.sair_da_vista(mundo);
        }
        self.janela = None;
        self.gesto = Gesto::Nenhum;
        self.ferramenta = FerramentaDaPrancha::Selecionar;
        let Some(id) = prancha else {
            self.largar_prancha();
            return Ok(());
        };
        if mundo.projeto.obter(id).is_none() {
            return Err("A prancha não existe mais.".to_owned());
        }
        if mundo.projeto.vista().desenho_da_prancha(id).is_none() {
            mundo.transacao("Desenho da prancha", |tx| {
                tx.garantir_desenho_da_prancha(id)
            })?;
            self.sincronizar(mundo);
        }
        let alvo = Self::alvo_do_papel(mundo.projeto, id)
            .ok_or_else(|| "A prancha não tem folha.".to_owned())?;
        self.prancha = Some(id);
        self.montada = None;
        self.planta.definir_alvo(alvo);
        self.enquadrar_folha(mundo);
        Ok(())
    }

    fn alvo_do_papel(projeto: &Projeto, prancha: Id<Prancha>) -> Option<AlvoDaEdicao> {
        let (desenho, d) = projeto.vista().desenho_da_prancha(prancha)?;
        let folha = folha_aberta(&d.documento)?;
        Some(AlvoDaEdicao::Papel { desenho, folha })
    }

    /// Cria uma prancha e a abre. Se há carimbo da empresa, ela já nasce com ele (no mesmo passo do
    /// desfazer).
    pub fn criar_prancha(
        &mut self,
        mundo: &mut Mundo<'_>,
        nome: &str,
        formato: FormatoDaPrancha,
    ) -> Result<Id<Prancha>, String> {
        self.sincronizar(mundo);
        let id = operacoes::criar_prancha_com_carimbo(
            mundo,
            nome,
            formato,
            self.carimbo_da_empresa.as_ref(),
        )?;
        self.ativar(mundo, Some(id))?;
        Ok(id)
    }

    /// Apaga a prancha (a ativa fecha a aba).
    pub fn apagar_prancha(
        &mut self,
        mundo: &mut Mundo<'_>,
        prancha: Id<Prancha>,
    ) -> Result<(), String> {
        self.sincronizar(mundo);
        if self.prancha == Some(prancha) {
            self.ativar(mundo, None)?;
        }
        operacoes::apagar_prancha(mundo, prancha)?;
        self.sincronizar(mundo);
        Ok(())
    }

    // ------------------------------------------------------------------ a visão

    pub fn definir_tamanho(&mut self, largura: f64, altura: f64) {
        self.planta.definir_tamanho(largura, altura);
    }

    /// A visão em **mm de papel**: o centro, os mm de papel por pixel e o tamanho da área. Dentro
    /// de uma vista, é a visão da vista levada ao papel.
    pub fn visao_do_papel(&self) -> Visao {
        let v = *self.planta.visao();
        match self.dentro {
            None => v,
            Some(d) => {
                let mut p = v;
                p.definir_centro(d.transformacao.para_papel(v.centro));
                p.definir_escala(v.escala() / f64::from(d.denominador));
                p
            }
        }
    }

    fn aplicar_visao_do_papel(&mut self, centro: Ponto2D, escala: f64) {
        let d = self.dentro;
        let v = self.planta.visao_mut();
        match d {
            None => {
                v.definir_centro(centro);
                v.definir_escala(escala);
            }
            Some(d) => {
                v.definir_centro(d.transformacao.para_vista(centro));
                v.definir_escala(escala * f64::from(d.denominador));
            }
        }
    }

    /// Do pixel da tela ao ponto do papel (mm).
    pub fn tela_para_papel(&self, px: (f64, f64)) -> Ponto2D {
        self.visao_do_papel().para_desenho(px)
    }

    /// Do ponto do papel (mm) ao pixel da tela.
    pub fn papel_para_tela(&self, p: Ponto2D) -> (f64, f64) {
        self.visao_do_papel().para_tela(p)
    }

    fn retangulo_da_folha(&self, projeto: &Projeto) -> Option<Retangulo> {
        projeto
            .obter(self.prancha?)
            .map(operacoes::retangulo_da_folha)
    }

    /// "Ajustar à tela": a folha inteira na área.
    pub fn enquadrar_folha(&mut self, mundo: &Mundo<'_>) {
        let Some(r) = self.retangulo_da_folha(mundo.projeto) else {
            return;
        };
        let caixa = (Ponto2D::novo(r.x0, r.y0), Ponto2D::novo(r.x1, r.y1));
        self.planta
            .definir_area_de_enquadramento(match self.dentro {
                None => Some(caixa),
                Some(_) => None,
            });
        let mut v = self.visao_do_papel();
        v.enquadrar(caixa);
        self.aplicar_visao_do_papel(v.centro, v.escala());
    }

    /// Informa o fator de escala da janela do sistema (1,0 = 100%, 1,5 = 150%). Valor que não é
    /// finito ou está fora de 0,25 a 8 vale 1.
    pub fn definir_fator_da_tela(&mut self, fator: f64) {
        self.fator_da_tela = if fator.is_finite() && (0.25..=8.0).contains(&fator) {
            fator
        } else {
            1.0
        };
    }

    /// O fator de escala da tela que a prancha usa.
    pub fn fator_da_tela(&self) -> f64 {
        self.fator_da_tela
    }

    /// Pixels físicos por mm de papel a "100%": 96 dpi **lógicos** vezes o fator da tela.
    fn pixels_por_mm_a_100(&self) -> f64 {
        PIXELS_POR_MM_A_100 * self.fator_da_tela
    }

    /// "100%": a folha no tamanho real a 96 dpi lógicos (1 mm de papel = 96/25,4 pixels lógicos,
    /// vezes o fator de escala da tela em pixels físicos), com o centro parado.
    pub fn zoom_100(&mut self) {
        let c = self.visao_do_papel().centro;
        self.aplicar_visao_do_papel(c, 1.0 / self.pixels_por_mm_a_100());
    }

    /// O zoom em % (100 = tamanho real a 96 dpi lógicos).
    pub fn zoom_em_porcento(&self) -> f64 {
        self.visao_do_papel().zoom() / self.pixels_por_mm_a_100() * 100.0
    }

    /// Aproxima (`fator` > 1) ou afasta (`fator` < 1) no centro da área.
    pub fn aproximar(&mut self, fator: f64) {
        self.planta.visao_mut().aproximar(fator);
    }

    /// Desloca a visão pelo arrasto de `(dx, dy)` pixels.
    pub fn deslocar_px(&mut self, dx: f64, dy: f64) {
        self.planta.visao_mut().deslocar_px(dx, dy);
    }

    /// A roda do mouse: zoom no cursor.
    pub fn roda(&mut self, mundo: &mut Mundo<'_>, passos: f64, px: (f64, f64)) {
        self.sincronizar(mundo);
        self.planta.roda(mundo, passos, px);
    }

    // ------------------------------------------------------------------ o que desenhar

    fn area_visivel(&self) -> Retangulo {
        let (a, b) = self.visao_do_papel().caixa_visivel();
        // 10% de folga para o deslocamento não gerar a vista ao primeiro pixel.
        let (fx, fy) = ((b.x - a.x) * 0.1, (b.y - a.y) * 0.1);
        Retangulo {
            x0: a.x.min(b.x) - fx,
            y0: a.y.min(b.y) - fy,
            x1: a.x.max(b.x) + fx,
            y1: a.y.max(b.y) + fy,
        }
    }

    /// A prancha ativa montada (as vistas geradas do modelo atual, a moldura, o carimbo com a data
    /// de hoje), em cache: refeita só quando o projeto, as tabelas de penas, a data ou o conjunto
    /// de janelas visíveis mudam. As vistas fora da área visível não são geradas. `None` sem
    /// prancha aberta.
    pub fn montar(&mut self, mundo: &Mundo<'_>) -> Option<Arc<MontadaDaPrancha>> {
        self.sincronizar(mundo);
        let id = self.prancha?;
        let versao = Self::versao_efetiva(mundo);
        let area = self.area_visivel();
        let pedidas: Vec<Id<Entidade2D>> = operacoes::janelas_da_prancha(mundo.projeto, id)
            .into_iter()
            .filter(|j| {
                let r = j.retangulo;
                r.x1 >= area.x0 && r.x0 <= area.x1 && r.y1 >= area.y0 && r.y0 <= area.y1
            })
            .map(|j| j.id)
            .collect();
        let chave = ChaveDaMontada {
            prancha: id,
            versao,
            hoje: self.hoje.clone(),
            tabelas: self.versao_das_tabelas,
            pedidas,
        };
        if let Some((c, m)) = &self.montada
            && *c == chave
        {
            return Some(Arc::clone(m));
        }
        let opcoes = OpcoesDaPrancha {
            hoje: self.hoje.clone(),
            area_visivel: Some([area.x0, area.y0, area.x1, area.y1]),
            ..OpcoesDaPrancha::default()
        };
        // S7: a tela mostra o mesmo selo que o PDF do editor: o da exportação, só nas pranchas do
        // caderno, numa cópia (o projeto do usuário não muda).
        let base: &Projeto = mundo.projeto;
        let copia = cad2d::caderno::projeto_com_selo_da_exportacao(base, &[id]);
        let projeto: &Projeto = copia.as_ref().unwrap_or(base);
        let exibicao = montar_prancha(
            projeto,
            id,
            VersaoDoModelo::nova(self.identidade, versao),
            &mut self.cache,
            &opcoes,
        )
        .ok()?;
        let p = projeto.obter(id)?;
        let tabela = resolver_tabela(p.tabela_de_penas.as_deref(), self.tabelas.da_empresa());
        let m = Arc::new(MontadaDaPrancha {
            prancha: id,
            exibicao,
            tabela,
            versao,
        });
        self.montada = Some((chave, Arc::clone(&m)));
        Some(m)
    }

    /// O que desenhar por cima da prancha montada. `None` sem prancha aberta.
    pub fn quadro(&mut self, mundo: &Mundo<'_>) -> Option<QuadroDaPrancha> {
        self.sincronizar(mundo);
        let id = self.prancha?;
        let janelas = operacoes::janelas_da_prancha(mundo.projeto, id);
        let tol = self.visao_do_papel().em_unidades(TOLERANCIA_DA_ALCA_PX);
        let cursor = self.ultimo_px.map(|px| self.tela_para_papel(px));
        let selecionada = self
            .janela
            .and_then(|j| janelas.iter().find(|i| i.id == j).cloned());
        let alcas = match (&selecionada, self.dentro) {
            (Some(i), None) if !i.travada => {
                let r = match self.gesto {
                    Gesto::Redimensionar { janela, atual, .. } if janela == i.id => atual,
                    Gesto::Mover { janela, atual, .. } if janela == i.id => atual,
                    _ => i.retangulo,
                };
                let quente = cursor.and_then(|c| alca_em(&r, c, tol));
                Canto::TODOS
                    .into_iter()
                    .map(|c| AlcaDaJanela {
                        canto: c,
                        ponto: r.canto(c),
                        quente: Some(c) == quente,
                    })
                    .collect()
            }
            _ => Vec::new(),
        };
        let retangulo_em_gesto = match self.gesto {
            Gesto::Mover {
                janela,
                atual,
                andou: true,
                ..
            } => Some((janela, atual)),
            Gesto::Redimensionar { janela, atual, .. } => Some((janela, atual)),
            _ => None,
        };
        let planta = self.planta.quadro(mundo);
        Some(QuadroDaPrancha {
            planta,
            visao: self.visao_do_papel(),
            dentro: self.dentro,
            papel: self
                .prancha
                .and_then(|p| mundo.projeto.obter(p))
                .map_or((0.0, 0.0), |p| p.formato.dimensoes()),
            janelas,
            janela_selecionada: selecionada.map(|i| i.id),
            alcas,
            retangulo_em_gesto,
            ferramenta: self.ferramenta,
            espessuras_visiveis: self.espessuras,
            mensagem: self.mensagem.clone(),
        })
    }

    // ------------------------------------------------------------------ janelas

    fn info_da_janela(&self, projeto: &Projeto, j: Id<Entidade2D>) -> Option<InfoDaJanela> {
        operacoes::janelas_da_prancha(projeto, self.prancha?)
            .into_iter()
            .find(|i| i.id == j)
    }

    /// A janela de cima sob o ponto do papel.
    pub fn janela_em(&self, projeto: &Projeto, papel: Ponto2D) -> Option<InfoDaJanela> {
        operacoes::janelas_da_prancha(projeto, self.prancha?)
            .into_iter()
            .rev()
            .find(|i| i.retangulo.contem(papel))
    }

    /// Seleciona a janela (ou nenhuma) e limpa a seleção do que se desenhou no papel.
    pub fn selecionar_janela(&mut self, mundo: &Mundo<'_>, janela: Option<Id<Entidade2D>>) {
        self.sincronizar(mundo);
        self.janela = janela.filter(|j| self.info_da_janela(mundo.projeto, *j).is_some());
        if self.janela.is_some() {
            self.planta.limpar_selecao();
        }
    }

    /// A extensão (a caixa do que a vista desenha), pelo cache de vistas.
    fn extensao_da_vista(
        &mut self,
        mundo: &Mundo<'_>,
        vista: Id<DefinicaoDeVista>,
    ) -> Option<(Ponto2D, Ponto2D)> {
        let versao = self.versao_do_modelo(mundo);
        let v = self.cache.obter(
            mundo.projeto,
            vista,
            versao,
            LimitesDaVista::default(),
            &cad2d::exibicao::OpcoesExibicao::default(),
        );
        let den = mundo.projeto.obter(vista).map(|d| d.escala.denominador());
        match v.estado {
            EstadoDaVista::Pronta => v
                .exibicao
                .limites()
                .map(|l| operacoes::alargar_extensao(l, den.unwrap_or(1))),
            EstadoDaVista::Indisponivel(_) => None,
        }
    }

    /// Põe na folha uma janela que mostra `vista`, centrada em `onde` (mm de papel; `None`: no
    /// meio da área útil), com o tamanho da vista na escala dela, limitado à área útil. A janela
    /// nova fica selecionada. Um passo de desfazer.
    pub fn colocar_vista(
        &mut self,
        mundo: &mut Mundo<'_>,
        vista: Id<DefinicaoDeVista>,
        onde: Option<Ponto2D>,
    ) -> Result<Id<Entidade2D>, String> {
        self.sincronizar(mundo);
        let prancha = self
            .prancha
            .ok_or_else(|| "Abra uma prancha antes de pôr uma vista nela.".to_owned())?;
        if self.dentro.is_some() {
            return Err("Saia da vista (Esc) antes de pôr outra vista na folha.".to_owned());
        }
        let ext = self.extensao_da_vista(mundo, vista);
        let id = operacoes::criar_janela(mundo, prancha, vista, onde, ext)?;
        self.sincronizar(mundo);
        self.janela = Some(id);
        self.planta.limpar_selecao();
        self.ferramenta = FerramentaDaPrancha::Selecionar;
        self.mensagem = "Vista posta na folha.".to_owned();
        Ok(id)
    }

    /// Cria a vista de detalhe do móvel (1:10) e a põe na folha.
    pub fn colocar_detalhe_do_movel(
        &mut self,
        mundo: &mut Mundo<'_>,
        movel: Id<Movel>,
        onde: Option<Ponto2D>,
    ) -> Result<Id<Entidade2D>, String> {
        let tipo = modelo::TipoDaVista::Detalhe { movel };
        let nome = operacoes::nome_padrao_da_vista(mundo.projeto, &tipo);
        let escala = operacoes::escala_padrao_da_vista(&tipo).denominador();
        let vista = operacoes::criar_vista(mundo, &nome, escala, tipo)?;
        self.colocar_vista(mundo, vista, onde)
    }

    /// Escolhe a vista para pôr: o próximo clique na folha a coloca.
    pub fn escolher_vista_para_colocar(&mut self, vista: Id<DefinicaoDeVista>) {
        self.ferramenta = FerramentaDaPrancha::ColocarVista(vista);
        self.mensagem = "Clique na folha para pôr a vista (Esc cancela).".to_owned();
    }

    /// Larga a ferramenta de pôr vista e volta a selecionar.
    pub fn voltar_a_selecionar(&mut self) {
        self.ferramenta = FerramentaDaPrancha::Selecionar;
        self.colocando = false;
    }

    /// Apaga a janela selecionada (travada: recusa).
    pub fn apagar_janela_selecionada(&mut self, mundo: &mut Mundo<'_>) -> Result<(), String> {
        self.sincronizar(mundo);
        let (prancha, janela) = self
            .prancha
            .zip(self.janela)
            .ok_or("Nenhuma janela selecionada.")?;
        operacoes::apagar_janela(mundo, prancha, janela)?;
        self.janela = None;
        self.sincronizar(mundo);
        Ok(())
    }

    /// Trava ou destrava a janela selecionada.
    pub fn travar_janela_selecionada(
        &mut self,
        mundo: &mut Mundo<'_>,
        travar: bool,
    ) -> Result<(), String> {
        self.sincronizar(mundo);
        let (prancha, janela) = self
            .prancha
            .zip(self.janela)
            .ok_or("Nenhuma janela selecionada.")?;
        operacoes::travar_janela(mundo, prancha, janela, travar)?;
        self.sincronizar(mundo);
        Ok(())
    }

    // ------------------------------------------------------------------ entrar e sair da vista

    /// Entra na vista que a janela mostra (o MSPACE do AutoCAD): os comandos da etapa 5 desenham
    /// nas coordenadas da vista, no desenho livre dela; as linhas geradas continuam só de leitura
    /// e capturam pontos. Recusa: janela sem vista, com a vista apagada ou indisponível, ou
    /// **girada** (o desenho usaria um eixo girado em relação à tela).
    pub fn entrar_na_vista(
        &mut self,
        mundo: &Mundo<'_>,
        janela: Id<Entidade2D>,
    ) -> Result<(), String> {
        self.sincronizar(mundo);
        let prancha = self.prancha.ok_or("Abra uma prancha primeiro.")?;
        if self.dentro.is_some() {
            return Err("Já se está dentro de uma vista: saia dela (Esc) antes.".to_owned());
        }
        let (_, j) = lugar_da_janela(mundo.projeto, prancha, janela)?;
        let vista = j
            .vista
            .ok_or("Esta janela não mostra uma vista do modelo: não há o que editar nela.")?;
        let definicao = mundo
            .projeto
            .obter(vista)
            .ok_or("A vista desta janela foi apagada: não dá para desenhar nela.")?;
        if j.estado == 0 {
            return Err("A janela está desligada.".to_owned());
        }
        let den = definicao.escala.denominador();
        let nome = definicao.nome.clone();
        let t = TransformacaoDaVista::da_janela(&j, den)
            .ok_or("A janela está girada: volte o giro a 0 para desenhar nela.")?;
        let (estado, _) =
            estado_e_documentos_da_vista(mundo.projeto, vista, LimitesDaVista::default());
        if let EstadoDaVista::Indisponivel(m) = estado {
            return Err(format!(
                "A vista «{nome}» está indisponível ({m}): não dá para desenhar nela."
            ));
        }
        // A visão de agora, vista de dentro da janela: o que se vê fica no mesmo lugar.
        let antes = self.visao_do_papel();
        self.dentro = Some(DentroDaVista {
            janela,
            vista,
            denominador: den,
            transformacao: t,
        });
        self.janela = Some(janela);
        self.ferramenta = FerramentaDaPrancha::Selecionar;
        // O segundo clique do duplo clique já começou um arrasto da janela: dentro da vista o
        // mouse não a move (o arrasto, com a mão tremendo, soltaria a janela em outro lugar).
        self.gesto = Gesto::Nenhum;
        self.gesto_proprio = false;
        self.planta.definir_alvo(AlvoDaEdicao::Vista {
            vista,
            denominador: den,
        });
        self.planta.definir_area_de_enquadramento(None);
        self.planta.dizer_onde_esta(&format!("Vista {nome}"));
        self.aplicar_visao_do_papel(antes.centro, antes.escala());
        self.mensagem =
            format!("Dentro da vista «{nome}» (1:{den}). Esc ou duplo clique fora sai.");
        Ok(())
    }

    /// Sai da vista: volta a desenhar no papel, com a visão onde ela estava.
    pub fn sair_da_vista(&mut self, mundo: &Mundo<'_>) {
        let Some(d) = self.dentro else { return };
        let antes = self.visao_do_papel();
        self.dentro = None;
        if let Some(alvo) = self
            .prancha
            .and_then(|p| Self::alvo_do_papel(mundo.projeto, p))
        {
            self.planta.definir_alvo(alvo);
        }
        self.planta.dizer_onde_esta("Prancha");
        if let Some(r) = self.retangulo_da_folha(mundo.projeto) {
            self.planta.definir_area_de_enquadramento(Some((
                Ponto2D::novo(r.x0, r.y0),
                Ponto2D::novo(r.x1, r.y1),
            )));
        }
        self.aplicar_visao_do_papel(antes.centro, antes.escala());
        self.janela = Some(d.janela);
        self.mensagem = "De volta à folha.".to_owned();
    }

    // ------------------------------------------------------------------ mouse e teclado

    /// O mouse andou até o pixel `px`.
    pub fn mover_mouse(&mut self, mundo: &mut Mundo<'_>, px: (f64, f64), mods: Modificadores) {
        self.sincronizar(mundo);
        self.ultimo_px = Some(px);
        self.planta.mover_mouse(mundo, px, mods);
        let Some(folha) = self.retangulo_da_folha(mundo.projeto) else {
            return;
        };
        let papel = self.tela_para_papel(px);
        match &mut self.gesto {
            Gesto::Mover {
                pegada,
                original,
                atual,
                inicio_px,
                andou,
                ..
            } => {
                if !*andou && (px.0 - inicio_px.0).hypot(px.1 - inicio_px.1) > LIMIAR_DE_ARRASTO_PX
                {
                    *andou = true;
                }
                if *andou {
                    let centro = Ponto2D::novo(papel.x - pegada.x, papel.y - pegada.y);
                    *atual = mover_retangulo(original, centro, &folha);
                }
            }
            Gesto::Redimensionar {
                canto,
                original,
                atual,
                ..
            } => {
                *atual = redimensionar_retangulo(original, *canto, papel, &folha);
            }
            Gesto::Nenhum => {}
        }
    }

    /// Um botão do mouse desceu em `px`.
    pub fn botao_baixo(
        &mut self,
        mundo: &mut Mundo<'_>,
        px: (f64, f64),
        botao: BotaoDoMouse,
        mods: Modificadores,
    ) {
        self.mover_mouse(mundo, px, mods);
        self.gesto_proprio = false;
        let Some(prancha) = self.prancha else { return };
        let encaminha = botao != BotaoDoMouse::Esquerdo
            || self.dentro.is_some()
            || self.planta.comando_ativo().is_some();
        if encaminha {
            self.planta.botao_baixo(mundo, px, botao, mods);
            return;
        }
        let papel = self.tela_para_papel(px);
        if let FerramentaDaPrancha::ColocarVista(_) = self.ferramenta {
            self.colocando = true;
            self.gesto_proprio = true;
            return;
        }
        // 1. Uma alça da janela selecionada.
        if let Some(j) = self.janela
            && let Some(info) = self.info_da_janela(mundo.projeto, j)
        {
            let tol = self.visao_do_papel().em_unidades(TOLERANCIA_DA_ALCA_PX);
            if let Some(canto) = alca_em(&info.retangulo, papel, tol) {
                if info.travada {
                    self.mensagem = format!("A janela {} está travada.", info.numero);
                } else {
                    self.gesto = Gesto::Redimensionar {
                        janela: j,
                        canto,
                        original: info.retangulo,
                        atual: info.retangulo,
                    };
                    self.gesto_proprio = true;
                }
                return;
            }
        }
        // 2. Um objeto desenhado no papel.
        if self.planta.entidade_sob_o_ponto(mundo, papel).is_some() {
            self.janela = None;
            self.planta.botao_baixo(mundo, px, botao, mods);
            return;
        }
        // 3. Uma janela.
        if let Some(info) = self.janela_em(mundo.projeto, papel) {
            self.janela = Some(info.id);
            self.planta.limpar_selecao();
            self.gesto_proprio = true;
            if info.travada {
                self.mensagem = format!(
                    "A janela {} está travada: destrave para mover.",
                    info.numero
                );
            } else {
                let c = info.retangulo.centro();
                self.gesto = Gesto::Mover {
                    janela: info.id,
                    pegada: Ponto2D::novo(papel.x - c.x, papel.y - c.y),
                    original: info.retangulo,
                    atual: info.retangulo,
                    inicio_px: px,
                    andou: false,
                };
            }
            return;
        }
        // 4. O vazio: limpa a janela e deixa a planta começar a caixa de seleção.
        self.janela = None;
        let _ = prancha;
        self.planta.botao_baixo(mundo, px, botao, mods);
    }

    /// Um botão do mouse subiu em `px`.
    pub fn botao_cima(
        &mut self,
        mundo: &mut Mundo<'_>,
        px: (f64, f64),
        botao: BotaoDoMouse,
        mods: Modificadores,
    ) {
        self.mover_mouse(mundo, px, mods);
        let proprio = std::mem::replace(&mut self.gesto_proprio, false);
        let papel = self.tela_para_papel(px);
        if botao == BotaoDoMouse::Esquerdo && proprio {
            let gesto = std::mem::replace(&mut self.gesto, Gesto::Nenhum);
            let prancha = self.prancha;
            match (gesto, prancha) {
                (
                    Gesto::Mover {
                        janela,
                        atual,
                        andou: true,
                        ..
                    },
                    Some(p),
                ) => {
                    if let Err(e) = operacoes::mover_janela(mundo, p, janela, atual.centro()) {
                        self.mensagem = e;
                    }
                    self.sincronizar(mundo);
                }
                (
                    Gesto::Redimensionar {
                        janela,
                        canto,
                        atual,
                        ..
                    },
                    Some(p),
                ) => {
                    let alvo = atual.canto(canto);
                    if let Err(e) = operacoes::redimensionar_janela(mundo, p, janela, canto, alvo) {
                        self.mensagem = e;
                    }
                    self.sincronizar(mundo);
                }
                _ => {}
            }
            if self.colocando {
                self.colocando = false;
                if let FerramentaDaPrancha::ColocarVista(v) = self.ferramenta
                    && let Err(e) = self.colocar_vista(mundo, v, Some(papel))
                {
                    self.mensagem = e;
                }
            }
            return;
        }
        self.planta.botao_cima(mundo, px, botao, mods);
    }

    /// Duplo clique em `px`: sobre uma janela de vista, entra na vista; dentro de uma vista, fora
    /// da janela, sai dela.
    pub fn duplo_clique(&mut self, mundo: &mut Mundo<'_>, px: (f64, f64)) {
        self.sincronizar(mundo);
        let papel = self.tela_para_papel(px);
        match self.dentro {
            Some(d) => {
                let dentro_da_janela = self
                    .info_da_janela(mundo.projeto, d.janela)
                    .is_some_and(|i| i.retangulo.contem(papel));
                if !dentro_da_janela {
                    self.planta_cancelar_comando(mundo);
                    self.sair_da_vista(mundo);
                }
            }
            None => {
                if self.planta.comando_ativo().is_some() {
                    return;
                }
                if let Some(info) = self.janela_em(mundo.projeto, papel)
                    && let Err(e) = self.entrar_na_vista(mundo, info.id)
                {
                    self.mensagem = e;
                }
            }
        }
    }

    fn planta_cancelar_comando(&mut self, mundo: &mut Mundo<'_>) {
        if self.planta.comando_ativo().is_some() {
            self.planta.tecla(mundo, TeclaDeComando::Esc);
        }
    }

    /// Uma tecla de comando. Esc cancela, na ordem: o arrasto da janela, o comando, a seleção, a
    /// ferramenta de pôr vista, a janela selecionada e, por fim, **sai da vista**. Delete apaga a
    /// janela selecionada. O resto vai para a [`Planta`]. Devolve o texto que a seta do histórico
    /// põe na linha de comando.
    pub fn tecla(&mut self, mundo: &mut Mundo<'_>, tecla: TeclaDeComando) -> Option<String> {
        self.sincronizar(mundo);
        match tecla {
            TeclaDeComando::Esc => {
                if !matches!(self.gesto, Gesto::Nenhum) {
                    self.gesto = Gesto::Nenhum;
                    self.gesto_proprio = false;
                    self.colocando = false;
                    return None;
                }
                if self.planta.comando_ativo().is_some() || self.planta.tem_selecao() {
                    return self.planta.tecla(mundo, tecla);
                }
                if self.ferramenta != FerramentaDaPrancha::Selecionar {
                    self.voltar_a_selecionar();
                    self.mensagem = String::new();
                    return None;
                }
                if self.dentro.is_some() {
                    self.sair_da_vista(mundo);
                    return None;
                }
                if self.janela.is_some() {
                    self.janela = None;
                    return None;
                }
                self.planta.tecla(mundo, tecla)
            }
            TeclaDeComando::Delete
                if self.janela.is_some()
                    && self.dentro.is_none()
                    && self.planta.comando_ativo().is_none()
                    && !self.planta.tem_selecao() =>
            {
                if let Err(e) = self.apagar_janela_selecionada(mundo) {
                    self.mensagem = e;
                }
                None
            }
            _ => {
                let r = self.planta.tecla(mundo, tecla);
                self.sincronizar(mundo);
                r
            }
        }
    }

    /// Um botão da barra (Cota, Texto, Linha...): o mesmo caminho da linha de comando. No papel
    /// valem em mm de papel; dentro de uma vista, nas coordenadas dela.
    pub fn acionar(&mut self, mundo: &mut Mundo<'_>, f: Ferramenta2D) {
        self.sincronizar(mundo);
        self.ferramenta = FerramentaDaPrancha::Selecionar;
        self.janela = None;
        self.planta.acionar(mundo, f);
    }

    /// O texto da linha de comando com Enter.
    pub fn linha_enter(&mut self, mundo: &mut Mundo<'_>, texto: &str) {
        self.sincronizar(mundo);
        self.planta.linha_enter(mundo, texto);
        self.sincronizar(mundo);
    }

    // ------------------------------------------------------------------ carimbo da empresa

    /// O carimbo da empresa, se há (as pranchas novas nascem com ele).
    pub fn carimbo_da_empresa(&self) -> Option<&CarimboDaEmpresa> {
        self.carimbo_da_empresa.as_ref()
    }

    /// Aplica o carimbo importado ([`operacoes::aplicar_carimbo_importado`]: um passo do
    /// desfazer) e, com `guardar_como_da_empresa`, o guarda também como o carimbo da empresa
    /// (marca para gravar no disco; ver [`tomar_carimbo_da_empresa_para_gravar`]
    /// (Self::tomar_carimbo_da_empresa_para_gravar)). Se a aplicação é recusada, nada é guardado.
    pub fn aplicar_carimbo(
        &mut self,
        mundo: &mut Mundo<'_>,
        escopo: operacoes::EscopoDoCarimbo,
        pacote: &PacoteDoCarimbo,
        destinos: &[DestinoDoCampo],
        guardar_como_da_empresa: bool,
    ) -> Result<operacoes::CarimboAplicado, String> {
        self.sincronizar(mundo);
        let empresa = if guardar_como_da_empresa {
            Some(CarimboDaEmpresa::novo(pacote, destinos).map_err(|e| e.to_string())?)
        } else {
            None
        };
        let r = operacoes::aplicar_carimbo_importado(mundo, escopo, pacote, destinos)?;
        if let Some(e) = empresa {
            self.definir_carimbo_da_empresa(Some(e));
        }
        self.sincronizar(mundo);
        Ok(r)
    }

    /// Define (ou tira, com `None`) o carimbo da empresa e marca para gravar. Não mexe nas pranchas
    /// que já existem.
    pub fn definir_carimbo_da_empresa(&mut self, carimbo: Option<CarimboDaEmpresa>) {
        if self.carimbo_da_empresa != carimbo {
            self.carimbo_da_empresa = carimbo;
            self.carimbo_da_empresa_alterado = true;
        }
    }

    /// Carrega o carimbo da empresa dos dois arquivos da configuração (`json` e `dxf`). **Nunca
    /// falha**: par que não confere, JSON estragado ou DXF que o leitor recusa viram um aviso (em
    /// português) e o carimbo padrão continua valendo. `None` nos dois: não há carimbo da empresa,
    /// sem aviso.
    pub fn carregar_carimbo_da_empresa(
        &mut self,
        json: Option<&str>,
        dxf: Option<&[u8]>,
    ) -> Vec<String> {
        self.carimbo_da_empresa = None;
        self.carimbo_da_empresa_alterado = false;
        match (json, dxf) {
            (None, None) => Vec::new(),
            (Some(j), Some(d)) => match CarimboDaEmpresa::ler(j, d) {
                Ok(c) => {
                    self.carimbo_da_empresa = Some(c);
                    Vec::new()
                }
                Err(e) => vec![format!(
                    "Não deu para ler o carimbo da empresa: {e}. As pranchas novas usam o carimbo \
                     padrão."
                )],
            },
            _ => vec![
                "O carimbo da empresa está incompleto (falta o DXF ou a configuração dele). As \
                 pranchas novas usam o carimbo padrão."
                    .to_owned(),
            ],
        }
    }

    /// O que falta gravar do carimbo da empresa: `Some(Some(arquivos))` para gravar, `Some(None)`
    /// para apagar os arquivos (a empresa voltou ao padrão), `None` se nada mudou. A marca só sai
    /// com [`confirmar_gravacao_do_carimbo_da_empresa`](Self::confirmar_gravacao_do_carimbo_da_empresa).
    pub fn tomar_carimbo_da_empresa_para_gravar(
        &self,
    ) -> Option<Result<Option<ArquivosDoCarimbo>, String>> {
        if !self.carimbo_da_empresa_alterado {
            return None;
        }
        Some(match &self.carimbo_da_empresa {
            Some(c) => c.para_gravar().map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        })
    }

    /// Falta gravar (ou apagar) o carimbo da empresa no disco.
    pub fn carimbo_da_empresa_alterado(&self) -> bool {
        self.carimbo_da_empresa_alterado
    }

    /// A gravação deu certo: tira a marca.
    pub fn confirmar_gravacao_do_carimbo_da_empresa(&mut self) {
        self.carimbo_da_empresa_alterado = false;
    }

    // ------------------------------------------------------------------ penas, exportar, imprimir

    /// As tabelas de penas da empresa (só leitura).
    pub fn tabelas(&self) -> &GerenciadorDeTabelas {
        &self.tabelas
    }

    /// Edita as tabelas de penas da empresa; a prancha montada é refeita (a tabela pode ter
    /// mudado). Depois, [`tomar_tabelas_para_gravar`](Self::tomar_tabelas_para_gravar).
    pub fn editar_tabelas<R>(&mut self, f: impl FnOnce(&mut GerenciadorDeTabelas) -> R) -> R {
        self.versao_das_tabelas += 1;
        f(&mut self.tabelas)
    }

    /// Carrega as tabelas da empresa do texto do arquivo. Devolve os avisos (arquivo estragado,
    /// tabela inválida...); nunca falha.
    pub fn carregar_tabelas(&mut self, texto: &str) -> Vec<String> {
        let (g, avisos) = GerenciadorDeTabelas::de_texto(texto);
        self.tabelas = g;
        self.renomeacoes.clear();
        self.versao_das_tabelas += 1;
        avisos
    }

    /// O texto do arquivo de tabelas, se mudou desde a última vez.
    pub fn tomar_tabelas_para_gravar(&mut self) -> Option<String> {
        self.tabelas.tomar_para_gravar()
    }

    /// Como [`tomar_tabelas_para_gravar`](Self::tomar_tabelas_para_gravar), juntando com o que está
    /// no arquivo agora (`do_disco`): outra instância do programa pode ter gravado tabelas. Depois
    /// de gravar, [`confirmar_gravacao_das_tabelas`](Self::confirmar_gravacao_das_tabelas).
    pub fn tomar_tabelas_para_gravar_mesclando(
        &mut self,
        do_disco: Option<&str>,
    ) -> Option<String> {
        self.tabelas.tomar_para_gravar_mesclando(do_disco)
    }

    /// A gravação do texto que `tomar_tabelas_para_gravar_mesclando` entregou deu certo: as
    /// tabelas da outra instância passam a valer aqui. Devolve `true` se a lista mudou.
    pub fn confirmar_gravacao_das_tabelas(&mut self) -> bool {
        let mudou = self.tabelas.gravacao_confirmada();
        if mudou {
            self.versao_das_tabelas += 1;
        }
        mudou
    }

    /// A gravação falhou: marca as tabelas como alteradas de novo, para a próxima tentativa.
    pub fn remarcar_tabelas_para_gravar(&mut self) {
        self.tabelas.remarcar_para_gravar();
    }

    /// Renomeia uma tabela da empresa **e** as pranchas que a usavam (um passo de desfazer para as
    /// pranchas; desfazer e refazer esse passo leva a tabela junto, ver
    /// [`acompanhar_renomeacoes`](Self::acompanhar_renomeacoes)). Em projeto somente leitura a
    /// renomeação **não acontece** (nem a tabela nem as pranchas mudam). Devolve quantas pranchas
    /// foram acompanhadas.
    pub fn renomear_tabela(
        &mut self,
        mundo: &mut Mundo<'_>,
        antiga: &str,
        nova: &str,
    ) -> Result<usize, String> {
        self.sincronizar(mundo);
        if mundo.somente_leitura {
            return Err("O projeto está aberto somente para leitura.".to_owned());
        }
        let usam: Vec<Id<Prancha>> = mundo
            .projeto
            .pranchas()
            .iter()
            .filter(|(_, p)| {
                p.tabela_de_penas
                    .as_deref()
                    .is_some_and(|t| modelo::mesmo_nome(t.trim(), antiga.trim()))
            })
            .map(|(id, _)| id)
            .collect();
        self.editar_tabelas(|g| g.renomear(antiga, nova))?;
        let nova = nova.trim().to_owned();
        if !usam.is_empty() {
            let r = mundo.transacao("Renomear tabela de penas", |tx| {
                for id in &usam {
                    tx.alterar(*id, |p: &mut Prancha| {
                        p.tabela_de_penas = Some(nova.clone())
                    })?;
                }
                Ok(())
            });
            if let Err(e) = r {
                // As pranchas não mudaram: a tabela volta ao nome que tinha.
                let _ = self.editar_tabelas(|g| g.renomear(&nova, antiga.trim()));
                return Err(e);
            }
            self.renomeacoes.push(RenomeacaoDeTabela {
                antiga: antiga.trim().to_owned(),
                nova,
                pranchas: usam.clone(),
            });
            if self.renomeacoes.len() > MAX_RENOMEACOES_LEMBRADAS {
                self.renomeacoes.remove(0);
            }
        }
        self.sincronizar(mundo);
        Ok(usam.len())
    }

    /// Gera o(s) PDF(s) do pedido (a data de hoje é a de [`definir_hoje`](Self::definir_hoje)).
    /// Os avisos vêm junto para a tela mostrar **antes de gravar**.
    pub fn exportar(
        &mut self,
        mundo: &Mundo<'_>,
        quais: Quais,
        como: ComoSai,
    ) -> Result<SaidaDePdfs, String> {
        self.exportar_com_logotipo(mundo, quais, como, None)
    }

    /// Como [`exportar`](Self::exportar), com o logotipo do escritório no carimbo de arquitetura (PR
    /// 9b, item B). `None` não põe logotipo; o caminho que não abre vira aviso.
    pub fn exportar_com_logotipo(
        &mut self,
        mundo: &Mundo<'_>,
        quais: Quais,
        como: ComoSai,
        logotipo: Option<super::saida::LogotipoDoEscritorio<'_>>,
    ) -> Result<SaidaDePdfs, String> {
        self.sincronizar(mundo);
        let versao = self.versao_do_modelo(mundo);
        gerar_pdfs(
            mundo.projeto,
            versao,
            &mut self.cache,
            self.tabelas.da_empresa(),
            &PedidoDeExportacao {
                quais,
                como,
                hoje: self.hoje.clone(),
            },
            logotipo,
        )
    }

    /// Gera o(s) DXF(s) do pedido (um layout por prancha; a data de hoje é a de
    /// [`definir_hoje`](Self::definir_hoje)). Os avisos vêm junto para a tela mostrar **antes de
    /// gravar**.
    pub fn exportar_dxf(
        &mut self,
        mundo: &Mundo<'_>,
        quais: Quais,
        como: ComoSai,
    ) -> Result<SaidaDeDxfs, String> {
        self.sincronizar(mundo);
        gerar_dxfs(
            mundo.projeto,
            &PedidoDeExportacao {
                quais,
                como,
                hoje: self.hoje.clone(),
            },
        )
    }

    /// Prepara a impressão da prancha ativa (pelo PDF). `pid` é o número do processo (para o nome
    /// do temporário); a sequência é do estado.
    pub fn imprimir(&mut self, mundo: &Mundo<'_>, pid: u32) -> Result<Impressao, String> {
        self.imprimir_com_logotipo(mundo, pid, None)
    }

    /// Como [`imprimir`](Self::imprimir), com o logotipo do escritório (PR 9b, item B).
    pub fn imprimir_com_logotipo(
        &mut self,
        mundo: &Mundo<'_>,
        pid: u32,
        logotipo: Option<super::saida::LogotipoDoEscritorio<'_>>,
    ) -> Result<Impressao, String> {
        self.sincronizar(mundo);
        let prancha = self.prancha.ok_or("Abra uma prancha para imprimir.")?;
        self.sequencia_de_impressao += 1;
        let versao = self.versao_do_modelo(mundo);
        preparar_impressao(
            mundo.projeto,
            versao,
            &mut self.cache,
            self.tabelas.da_empresa(),
            prancha,
            &self.hoje.clone(),
            (pid, self.sequencia_de_impressao),
            logotipo,
        )
    }
}

#[cfg(test)]
mod testes_s7 {
    use super::*;
    use cad2d::caderno::{OpcoesDoCaderno, aplicar, gerar};
    use cad2d::exibicao::FormaPrimitiva;
    use modelo::{Agua, Cobertura, Fase, Historico, Nivel, PontoPlanta};

    /// S7 (revisão 2 do PR 130): a tela mostra o mesmo selo que o PDF do editor. Com pendência
    /// aberta, a prancha do caderno mostra CONFERIR na tela, e o carimbo gravado no projeto não muda.
    #[test]
    fn s7_a_tela_mostra_o_selo_da_exportacao_e_o_projeto_nao_muda() {
        let mut projeto = Projeto::novo("S7");
        let nivel = projeto
            .transacao("nível", |tx| {
                Ok(tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2800.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                }))
            })
            .expect("nível")
            .0;
        let plano = gerar(&projeto, &OpcoesDoCaderno::default());
        let res = aplicar(&mut projeto, &plano).expect("aplicar caderno");
        let id = res.pranchas_criadas[0];
        projeto
            .transacao("cobertura sem caimento", |tx| {
                tx.inserir(Cobertura {
                    nivel,
                    contorno: vec![
                        PontoPlanta::novo(0.0, 0.0),
                        PontoPlanta::novo(4000.0, 0.0),
                        PontoPlanta::novo(4000.0, 3000.0),
                        PontoPlanta::novo(0.0, 3000.0),
                    ],
                    aguas: vec![Agua {
                        aresta_baixa: (0, 1),
                        caimento: None,
                    }],
                    beiral: 0.0,
                    platibanda: None,
                    material: None,
                    acabamento: String::new(),
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                Ok(())
            })
            .expect("cobertura");

        let mut historico = Historico::default();
        let mut mundo = Mundo::novo(&mut projeto, &mut historico);
        let mut estado = EstadoDaPrancha::novo();
        estado.ativar(&mut mundo, Some(id)).expect("ativar prancha");
        let montada = estado.montar(&mundo).expect("prancha montada na tela");
        let conferir =
            montada.exibicao.exibicao.primitivas.iter().any(
                |p| matches!(&p.forma, FormaPrimitiva::Texto(t) if t.texto.contains("CONFERIR")),
            );
        assert!(
            conferir,
            "a tela não mostra CONFERIR com a pendência aberta, como o PDF do editor"
        );
        drop(montada);
        drop(mundo);

        let gravado = projeto.obter(id).expect("prancha do caderno");
        assert!(
            !gravado
                .carimbo
                .campos
                .values()
                .any(|v| v.contains("CONFERIR")),
            "a tela não pode gravar o selo no projeto"
        );
    }
}
