//! A sessão de edição: tudo o que a tela precisa saber, sem tela e sem GPU.
//!
//! Guarda o [`Projeto`] e o seu [`Historico`], as cenas importadas, a câmera, a seleção, a
//! fita métrica, as linhas-guia, as abas e a configuração do usuário. A tela (pacote `app`)
//! traduz eventos do sistema para chamadas daqui e desenha o que a sessão diz.
//!
//! # Desfazer e refazer
//!
//! Só mudanças do projeto (importar decoração, por enquanto) entram no histórico; câmera,
//! seleção e fita não. As chamadas a `Historico::desfazer/refazer` ficam **todas** em
//! [`Sessao::passo_do_historico`], para adaptar a um retorno diferente num lugar só.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use importador::recursos::{ErroRecurso, Recursos, RecursosEmMemoria};
use importador::{ErroImportacao, Formato, Opcoes, ler_bytes};
use modelo::{Ambiente, Historico, Id, ObjetoMalha, Projeto, Recurso, Registro, Transformacao};
use vista3d::matematica::{Caixa3, somar as add_ou};
use vista3d::{CameraVista, CenaVista, Linha3d, ModoVista, ReferenciaObjeto, caixa_da_decoracao};

use crate::abas::AreaDeVistas;
use crate::camera::{Camera, TipoProjecao, VistaPronta};
use crate::configuracao::Configuracao;
use crate::fita::{
    ContextoSnap, ErroFita, Fita, Medicao, Snap, TOLERANCIA_PADRAO_PX, TipoSnap, achar_snap,
};
use crate::mouse::{AcaoCamera, Botoes, EsquemaMouse, Modificadores};
use crate::recurso_arquivo::{
    EXTENSAO_PACOTE, desempacotar, empacotar, hash_sha256, tamanho_empacotado,
};
use crate::selecao::{
    Candidato, Contexto, Item, ModoSelecao, ParteProjetada, Retangulo, Selecao,
    selecionar_por_caixa,
};

/// A ferramenta ativa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ferramenta {
    Selecionar,
    FitaMetrica,
    /// Câmera: arrastar com o botão esquerdo gira a vista em volta do alvo.
    Orbitar,
    /// Câmera: arrastar com o botão esquerdo desloca a vista (panorâmica).
    Panoramica,
    /// Câmera: arrastar para cima aproxima, para baixo afasta.
    Zoom,
}

impl Ferramenta {
    /// Se é uma das ferramentas de câmera (o botão esquerdo move a vista, não seleciona).
    pub const fn e_de_camera(self) -> bool {
        matches!(
            self,
            Ferramenta::Orbitar | Ferramenta::Panoramica | Ferramenta::Zoom
        )
    }
}

/// Pixels lógicos de arrasto vertical por passo de zoom, com a ferramenta Zoom.
pub const PIXELS_POR_PASSO_DE_ZOOM: f64 = 40.0;

/// Por que uma importação falhou.
#[derive(Debug)]
pub enum ErroImportar {
    /// O arquivo não pôde ser lido como modelo 3D.
    Arquivo(ErroImportacao),
    /// O projeto recusou a mudança.
    Projeto(modelo::Erro),
    /// O projeto está aberto só para leitura.
    SomenteLeitura,
    /// O conteúdo da decoração (o modelo e os externos que ele leu) passa do que o arquivo do
    /// projeto aceita por recurso.
    DecoracaoGrande {
        nome: String,
        tamanho: u64,
        limite: u64,
    },
    /// Somada às decorações que o projeto já tem, a nova passaria do que o arquivo do projeto
    /// aceita no total.
    DecoracoesPassamDoTotal {
        nome: String,
        tamanho: u64,
        presente: u64,
        limite: u64,
        /// Quanto de `presente` é de decorações importadas e desfeitas que o arquivo ainda
        /// retém (só saem ao salvar, fechar e abrir o projeto de novo).
        retidas_sem_uso: u64,
    },
}

/// O que o arquivo do projeto aceita guardar de decorações. O programa os define a partir dos
/// limites do pacote `arquivo` (o editor não o conhece); sem eles a sessão não recusa nada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitesDeDecoracao {
    /// Tamanho máximo do conteúdo gravado de uma decoração (modelo e externos), em bytes.
    pub por_decoracao: u64,
    /// Soma máxima do conteúdo gravado de todas as decorações que o projeto cita, em bytes.
    pub total: u64,
}

/// Bytes em MiB com uma casa, para as mensagens ("256,0 MiB").
fn mib(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0)).replace('.', ",")
}

impl std::fmt::Display for ErroImportar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroImportar::Arquivo(e) => e.fmt(f),
            ErroImportar::Projeto(e) => write!(f, "O projeto recusou a importação: {e}"),
            ErroImportar::SomenteLeitura => {
                f.write_str("O projeto está aberto só para leitura: não dá para importar.")
            }
            ErroImportar::DecoracaoGrande {
                nome,
                tamanho,
                limite,
            } => write!(
                f,
                "{nome} tem {} com os arquivos que ele usa; o arquivo do projeto aceita até {} por decoração.",
                mib(*tamanho),
                mib(*limite)
            ),
            ErroImportar::DecoracoesPassamDoTotal {
                nome,
                tamanho,
                presente,
                limite,
                retidas_sem_uso,
            } => {
                write!(
                    f,
                    "{nome} ({}) não cabe no arquivo do projeto: as decorações que ele já tem somam {} e o limite é {}.",
                    mib(*tamanho),
                    mib(*presente),
                    mib(*limite)
                )?;
                if *retidas_sem_uso > 0 {
                    write!(
                        f,
                        " {} são de decorações importadas e desfeitas, que só saem da memória do arquivo quando você salva, fecha e abre o projeto de novo.",
                        mib(*retidas_sem_uso)
                    )?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ErroImportar {}

/// Folga entre a obra existente e uma decoração importada, em mm.
const FOLGA_DA_IMPORTACAO: f64 = 500.0;

/// A extensão que o recurso tem no projeto quando o conteúdo é o arquivo principal.
fn extensao_do_formato(formato: Formato) -> &'static str {
    match formato {
        Formato::Glb => "glb",
        Formato::Gltf => "gltf",
        Formato::Obj => "obj",
        Formato::Collada => "dae",
        Formato::TresDs => "3ds",
        _ => "bin",
    }
}

/// Adaptador de [`Recursos`] que registra o nome e os bytes de cada arquivo externo que o
/// importador consegue ler.
struct Registrador<'a> {
    interno: &'a dyn Recursos,
    lidos: RefCell<BTreeMap<String, Vec<u8>>>,
}

impl Recursos for Registrador<'_> {
    fn ler(&self, nome: &str, max_bytes: usize) -> Result<Vec<u8>, ErroRecurso> {
        let bytes = self.interno.ler(nome, max_bytes)?;
        self.lidos
            .borrow_mut()
            .insert(nome.to_string(), bytes.clone());
        Ok(bytes)
    }
}

/// Os bytes de um recurso importado: o arquivo principal e os externos que o importador leu
/// (`.bin` do glTF, `.mtl` do OBJ), por nome. **As texturas não entram**: o importador ainda
/// não lê imagens (não as pede a [`Recursos`]), então elas não são gravadas no projeto; quando a
/// vista passar a usá-las, o importador as pedirá e elas entrarão aqui sem mudar o formato. É o que o pacote `arquivo` precisa para gravar o
/// projeto sem perder a decoração.
///
/// O pacote `arquivo` guarda **um** conteúdo por recurso: [`conteudo_no_arquivo`](Self::conteudo_no_arquivo)
/// é o próprio arquivo principal quando não há externos, e um pacote
/// ([`crate::recurso_arquivo`]) com tudo quando há. O hash do recurso no projeto é o SHA-256
/// desse conteúdo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArquivosDoRecurso {
    /// Nome do arquivo principal, sem pasta (`casa.gltf`).
    pub nome_arquivo: String,
    /// Extensão que o recurso tem no projeto quando o conteúdo é o arquivo principal
    /// (`glb`, `obj`...).
    pub extensao_do_formato: String,
    pub principal: Vec<u8>,
    pub externos: BTreeMap<String, Vec<u8>>,
}

impl ArquivosDoRecurso {
    /// A extensão do recurso no pacote `arquivo`.
    pub fn extensao_no_arquivo(&self) -> &str {
        if self.externos.is_empty() {
            &self.extensao_do_formato
        } else {
            EXTENSAO_PACOTE
        }
    }

    /// O tamanho de [`conteudo_no_arquivo`](Self::conteudo_no_arquivo), sem montá-lo.
    pub fn tamanho_no_arquivo(&self) -> u64 {
        if self.externos.is_empty() {
            self.principal.len() as u64
        } else {
            tamanho_empacotado(&self.nome_arquivo, &self.principal, &self.externos)
        }
    }

    /// O conteúdo do recurso no pacote `arquivo` (o hash do recurso é o SHA-256 dele).
    pub fn conteudo_no_arquivo(&self) -> Cow<'_, [u8]> {
        if self.externos.is_empty() {
            Cow::Borrowed(&self.principal)
        } else {
            Cow::Owned(empacotar(
                &self.nome_arquivo,
                &self.principal,
                &self.externos,
            ))
        }
    }
}

/// Algo que não deu certo ao refazer a sessão a partir de um projeto aberto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AvisoAoAbrir {
    /// O conteúdo de uma decoração está no arquivo, mas não se deixou ler (modelo estragado ou
    /// de um formato que este programa não lê). O resto do projeto abre; a decoração não
    /// aparece na cena, mas o arquivo continua com os bytes dela e a tabela do projeto a cita:
    /// ela **é regravada como está**, sem perda.
    DecoracaoIlegivel { nome: String, motivo: String },
}

impl std::fmt::Display for AvisoAoAbrir {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AvisoAoAbrir::DecoracaoIlegivel { nome, motivo } => {
                write!(f, "Não foi possível ler a decoração {nome}: {motivo}")
            }
        }
    }
}

/// A sessão de edição.
pub struct Sessao {
    projeto: Projeto,
    historico: Historico,
    importadas: BTreeMap<Id<Recurso>, importador::Cena>,
    arquivos: BTreeMap<String, ArquivosDoRecurso>,
    camera: Camera,
    configuracao: Configuracao,
    selecao: Selecao,
    ferramenta: Ferramenta,
    fita: Fita,
    guias: Vec<Medicao>,
    abas: AreaDeVistas,
    modo_vista: ModoVista,
    viewport: (f64, f64),
    escala: f64,
    /// A câmera inicial foi enquadrada com o tamanho padrão da vista (1000 × 700); no primeiro
    /// tamanho real, enquadra de novo.
    enquadrar_no_primeiro_tamanho: bool,
    cena: Option<Arc<CenaVista>>,
    versao_cena: u64,
    mensagem: String,
    /// Registros aplicados ao projeto (transações, desfazer, refazer) que o programa ainda não
    /// entregou ao arquivo.
    registros_aplicados: Vec<Registro>,
    /// Sobe a cada registro aplicado; comparada com `versao_salva` diz se há alteração sem
    /// gravar.
    versao_do_projeto: u64,
    versao_salva: u64,
    somente_leitura: bool,
    limites_de_decoracao: Option<LimitesDeDecoracao>,
    /// Bytes que o arquivo retém por hash de recurso (o que já recebeu, citado ou não).
    retidos_no_arquivo: BTreeMap<String, u64>,
}

impl Sessao {
    /// Sessão sobre um projeto pronto (por exemplo, o que o pacote `arquivo` abrir).
    pub fn com_projeto(projeto: Projeto) -> Self {
        let mut s = Sessao {
            projeto,
            historico: Historico::default(),
            importadas: BTreeMap::new(),
            arquivos: BTreeMap::new(),
            camera: Camera::default(),
            configuracao: Configuracao::default(),
            selecao: Selecao::default(),
            ferramenta: Ferramenta::Selecionar,
            fita: Fita::default(),
            guias: Vec::new(),
            abas: AreaDeVistas::default(),
            modo_vista: ModoVista::default(),
            viewport: (1000.0, 700.0),
            escala: 1.0,
            enquadrar_no_primeiro_tamanho: true,
            cena: None,
            versao_cena: 0,
            mensagem: String::new(),
            registros_aplicados: Vec::new(),
            versao_do_projeto: 0,
            versao_salva: 0,
            somente_leitura: false,
            limites_de_decoracao: None,
            retidos_no_arquivo: BTreeMap::new(),
        };
        s.enquadrar_tudo();
        s
    }

    /// Sessão sobre um projeto lido de um arquivo: `recursos` são os conteúdos do pacote
    /// `arquivo` (nome `<hash>.<extensao>` → bytes). As decorações importadas voltam à cena;
    /// as que o arquivo não tem (o pacote já avisa) ficam de fora, e as que não se deixam ler
    /// vêm nos avisos.
    pub fn de_arquivo(
        projeto: Projeto,
        recursos: &BTreeMap<String, Vec<u8>>,
    ) -> (Self, Vec<AvisoAoAbrir>) {
        let mut s = Self::com_projeto(projeto);
        let mut avisos = Vec::new();
        let linhas: Vec<(Id<Recurso>, Recurso)> = s
            .projeto
            .recursos()
            .iter()
            .map(|(id, r)| (id, r.clone()))
            .collect();
        for (id, recurso) in linhas {
            let nome_no_arquivo = format!("{}.{}", recurso.hash, recurso.extensao);
            let Some(bytes) = recursos.get(&nome_no_arquivo) else {
                continue;
            };
            match s.ler_recurso_do_arquivo(&recurso, bytes) {
                Ok((cena, arquivos)) => {
                    s.importadas.insert(id, cena);
                    s.arquivos.insert(recurso.hash.clone(), arquivos);
                }
                Err(motivo) => avisos.push(AvisoAoAbrir::DecoracaoIlegivel {
                    nome: recurso.nome_original.clone(),
                    motivo,
                }),
            }
        }
        s.invalidar_cena();
        s.enquadrar_tudo();
        (s, avisos)
    }

    fn ler_recurso_do_arquivo(
        &self,
        recurso: &Recurso,
        bytes: &[u8],
    ) -> Result<(importador::Cena, ArquivosDoRecurso), String> {
        let (nome_arquivo, principal, externos) = if recurso.extensao == EXTENSAO_PACOTE {
            desempacotar(bytes).map_err(|e| e.to_string())?
        } else {
            let nome = std::path::Path::new(&recurso.nome_original)
                .file_name()
                .map_or_else(
                    || recurso.nome_original.clone(),
                    |n| n.to_string_lossy().into(),
                );
            (nome, bytes.to_vec(), BTreeMap::new())
        };
        let extensao = std::path::Path::new(&nome_arquivo)
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_owned);
        let formato = Formato::detectar(extensao.as_deref(), &principal)
            .ok_or_else(|| ErroImportacao::FormatoDesconhecido { extensao }.to_string())?;
        let mut fonte = RecursosEmMemoria::novo();
        for (nome, conteudo) in &externos {
            fonte = fonte.com(nome, conteudo.clone());
        }
        let cena = ler_bytes(formato, &principal, &fonte, &Opcoes::default())
            .map_err(|e| e.to_string())?;
        let extensao_do_formato = if recurso.extensao == EXTENSAO_PACOTE {
            extensao_do_formato(formato).to_owned()
        } else {
            recurso.extensao.clone()
        };
        Ok((
            cena,
            ArquivosDoRecurso {
                nome_arquivo,
                extensao_do_formato,
                principal,
                externos,
            },
        ))
    }

    /// Sessão com o projeto vazio.
    pub fn nova() -> Self {
        Self::com_projeto(Projeto::novo("Sem título"))
    }

    pub fn com_configuracao(mut self, configuracao: Configuracao) -> Self {
        self.configuracao = configuracao;
        self
    }

    /// Troca a configuração do usuário (por exemplo, ao abrir outro projeto na mesma janela).
    pub fn definir_configuracao(&mut self, configuracao: Configuracao) {
        self.configuracao = configuracao;
    }

    /// Troca o esquema de mouse e devolve a configuração para o programa gravar.
    pub fn escolher_esquema(&mut self, esquema: EsquemaMouse) -> &Configuracao {
        self.configuracao.escolher_esquema(esquema);
        &self.configuracao
    }

    // ------------------------------------------------------------ leitura

    pub fn projeto(&self) -> &Projeto {
        &self.projeto
    }
    pub fn camera(&self) -> &Camera {
        &self.camera
    }
    pub fn selecao(&self) -> &Selecao {
        &self.selecao
    }
    pub fn ferramenta(&self) -> Ferramenta {
        self.ferramenta
    }
    pub fn fita(&self) -> &Fita {
        &self.fita
    }
    pub fn guias(&self) -> &[Medicao] {
        &self.guias
    }
    pub fn abas(&self) -> &AreaDeVistas {
        &self.abas
    }
    pub fn abas_mut(&mut self) -> &mut AreaDeVistas {
        &mut self.abas
    }
    pub fn configuracao(&self) -> &Configuracao {
        &self.configuracao
    }
    pub fn esquema(&self) -> EsquemaMouse {
        self.configuracao.esquema()
    }
    pub fn modo_vista(&self) -> ModoVista {
        self.modo_vista
    }
    pub fn historico(&self) -> &Historico {
        &self.historico
    }
    /// Última mensagem para a barra de status.
    pub fn mensagem(&self) -> &str {
        &self.mensagem
    }
    /// As cenas importadas por recurso (o projeto só guarda o recurso).
    pub fn cenas_importadas(&self) -> &BTreeMap<Id<Recurso>, importador::Cena> {
        &self.importadas
    }

    /// Os bytes (principal e externos) de cada recurso importado, por hash do recurso, para o
    /// pacote `arquivo` gravar depois. **Nunca encolhe** na sessão: desfazer uma importação
    /// não os apaga (o refazer precisa deles). Pendência: podar o que nenhum recurso do
    /// projeto usa ao salvar.
    pub fn arquivos_dos_recursos(&self) -> &BTreeMap<String, ArquivosDoRecurso> {
        &self.arquivos
    }

    /// A cena para desenhar e para os cliques (refeita só quando o projeto muda).
    pub fn cena(&mut self) -> Arc<CenaVista> {
        if self.cena.is_none() {
            self.cena = Some(Arc::new(CenaVista::montar(&self.projeto, &self.importadas)));
            self.versao_cena += 1;
        }
        Arc::clone(self.cena.as_ref().expect("cena montada acima"))
    }

    /// Sobe a cada vez que a cena é refeita: a tela compara para saber se precisa enviar a
    /// cena de novo para a GPU.
    pub fn versao_da_cena(&mut self) -> u64 {
        let _ = self.cena();
        self.versao_cena
    }

    fn invalidar_cena(&mut self) {
        self.cena = None;
    }

    pub fn definir_viewport(&mut self, largura: f64, altura: f64) {
        if largura > 0.0 && altura > 0.0 {
            self.viewport = (largura, altura);
            if self.enquadrar_no_primeiro_tamanho {
                // Só a primeira vez: depois a câmera é da pessoa.
                self.enquadrar_no_primeiro_tamanho = false;
                self.enquadrar_tudo();
            }
        }
    }

    pub fn viewport(&self) -> (f64, f64) {
        self.viewport
    }

    /// Fator de escala da tela (1,0 = 100%; 2,0 = 200%): quantos pixels físicos tem um pixel
    /// lógico. A vista e os eventos de mouse vêm em pixels **físicos**; a tolerância da fita e
    /// a velocidade da órbita são definidas em pixels **lógicos** e por isso multiplicam ou
    /// dividem por esse fator. Valor inválido (zero, negativo, infinito) é ignorado.
    pub fn definir_escala(&mut self, escala: f64) {
        if escala.is_finite() && escala > 0.0 {
            self.escala = escala;
        }
    }

    pub fn escala(&self) -> f64 {
        self.escala
    }

    fn aspecto(&self) -> f64 {
        self.viewport.0 / self.viewport.1
    }

    /// A câmera como a vista 3D a entende.
    pub fn camera_vista(&mut self) -> CameraVista {
        let caixa = self.cena().caixa();
        self.camera.para_vista(Some(&caixa))
    }

    // ------------------------------------------------------------ vista

    pub fn definir_modo_vista(&mut self, modo: ModoVista) {
        self.modo_vista = modo;
    }

    pub fn definir_vista(&mut self, vista: VistaPronta) {
        self.camera.definir_vista(vista);
    }

    pub fn alternar_projecao(&mut self) {
        self.camera.alternar_projecao();
    }

    pub fn definir_projecao(&mut self, projecao: TipoProjecao) {
        self.camera.definir_projecao(projecao);
    }

    pub fn enquadrar_tudo(&mut self) {
        let caixa = self.cena().caixa();
        let aspecto = self.aspecto();
        self.camera.enquadrar(&caixa, aspecto);
    }

    /// Enquadra a seleção; sem seleção, enquadra tudo.
    pub fn enquadrar_selecao(&mut self) {
        let cena = self.cena();
        let caixa = self
            .ids_destacados()
            .iter()
            .filter_map(|id| cena.objeto(*id))
            .fold(Caixa3::VAZIA, |c, o| c.uniao(o.caixa));
        if caixa.e_vazia() {
            self.enquadrar_tudo();
        } else {
            let aspecto = self.aspecto();
            self.camera.enquadrar(&caixa, aspecto);
        }
    }

    // ------------------------------------------------------------ mouse

    /// Arrasto com botões pressionados: aplica a ação de câmera do esquema (se houver) e a
    /// devolve. `dx` e `dy` em pixels desde o último evento.
    pub fn arrastar_camera(
        &mut self,
        botoes: Botoes,
        mods: Modificadores,
        dx: f64,
        dy: f64,
    ) -> AcaoCamera {
        let mut acao = self.esquema().acao_de_arrasto(botoes, mods);
        // As ferramentas de câmera dão ao botão esquerdo sozinho o que o esquema dá ao meio.
        if acao == AcaoCamera::Nada && botoes == Botoes::ESQUERDO {
            acao = match self.ferramenta {
                Ferramenta::Orbitar if mods.shift => AcaoCamera::Deslocar,
                Ferramenta::Orbitar => AcaoCamera::Orbitar,
                Ferramenta::Panoramica => AcaoCamera::Deslocar,
                Ferramenta::Zoom => AcaoCamera::Aproximar {
                    passos: -dy / (PIXELS_POR_PASSO_DE_ZOOM * self.escala),
                    no_cursor: false,
                },
                Ferramenta::Selecionar | Ferramenta::FitaMetrica => AcaoCamera::Nada,
            };
        }
        match acao {
            AcaoCamera::Orbitar => self.camera.orbitar(dx / self.escala, dy / self.escala),
            AcaoCamera::Deslocar => {
                let altura = self.viewport.1;
                self.camera.deslocar(dx, dy, altura);
            }
            AcaoCamera::Aproximar { passos, .. } if self.ferramenta == Ferramenta::Zoom => {
                let aspecto = self.aspecto();
                self.camera.aproximar(passos, None, aspecto);
            }
            _ => {}
        }
        acao
    }

    /// Roda do mouse (`passos` > 0 aproxima) com o cursor em pixels.
    pub fn roda(&mut self, passos: f64, cursor: (f64, f64)) -> AcaoCamera {
        let acao = self.esquema().acao_da_roda(passos);
        if let AcaoCamera::Aproximar { passos, no_cursor } = acao {
            let (l, a) = self.viewport;
            let ndc = no_cursor.then(|| (2.0 * cursor.0 / l - 1.0, 1.0 - 2.0 * cursor.1 / a));
            let aspecto = self.aspecto();
            self.camera.aproximar(passos, ndc, aspecto);
        }
        acao
    }

    pub fn duplo_clique_do_meio(&mut self) -> AcaoCamera {
        let acao = self.esquema().acao_de_duplo_clique_do_meio();
        if acao == AcaoCamera::EnquadrarTudo {
            self.enquadrar_tudo();
        }
        acao
    }

    // ------------------------------------------------------------ seleção

    /// O objeto do projeto por trás de um id da imagem de id (0 = fundo).
    pub fn objeto_do_id(&mut self, id: u32) -> Option<ReferenciaObjeto> {
        self.cena().objeto(id).map(|o| o.referencia)
    }

    /// Clique com o botão esquerdo no pixel cujo id é `id`. Com a ferramenta de seleção
    /// seleciona (Shift alterna, Ctrl soma, Ctrl+Shift tira); com a fita métrica, marca ponto.
    pub fn clicar(&mut self, id: u32, mods: Modificadores) {
        match self.ferramenta {
            Ferramenta::Selecionar => {
                let alvo = self.objeto_do_id(id);
                self.selecao
                    .clicar(alvo, ModoSelecao::dos_modificadores(mods));
            }
            Ferramenta::FitaMetrica => self.fita_clicar(),
            // Com uma ferramenta de câmera o clique não seleciona nem mede.
            Ferramenta::Orbitar | Ferramenta::Panoramica | Ferramenta::Zoom => {}
        }
    }

    /// Duplo clique com a ferramenta de seleção: entra no móvel e seleciona a chapa.
    pub fn duplo_clique(&mut self, id: u32) {
        if self.ferramenta == Ferramenta::Selecionar {
            let alvo = self.objeto_do_id(id);
            self.selecao.duplo_clique(alvo);
        }
    }

    /// Seleciona uma chapa por id (entra no móvel dela), sem passar pelo mouse.
    pub fn selecionar_chapa(&mut self, movel: Id<modelo::Movel>, chapa: Id<modelo::Chapa>) {
        self.selecao.selecionar_chapa(movel, chapa);
    }

    /// Esc: cancela a fita ou sai do contexto/limpa a seleção.
    pub fn tecla_esc(&mut self) {
        if self.ferramenta == Ferramenta::FitaMetrica {
            self.fita.cancelar();
            if !self.fita.ativa() {
                self.ferramenta = Ferramenta::Selecionar;
                // A dica da ferramenta volta ao rodapé.
                self.mensagem.clear();
            }
        } else if self.ferramenta.e_de_camera() {
            self.ferramenta = Ferramenta::Selecionar;
            self.mensagem.clear();
        } else {
            self.selecao.esc();
        }
    }

    /// Os ids de cena dos objetos que levam contorno de seleção.
    pub fn ids_destacados(&mut self) -> Vec<u32> {
        let cena = self.cena();
        let mut ids = Vec::new();
        for item in self.selecao.itens() {
            match item {
                Item::Movel(m) => {
                    ids.extend(cena.objetos.iter().filter_map(|o| match o.referencia {
                        ReferenciaObjeto::Chapa { movel, .. } if movel == m => Some(o.id),
                        _ => None,
                    }))
                }
                Item::Chapa(c) => {
                    ids.extend(cena.objetos.iter().filter_map(|o| match o.referencia {
                        ReferenciaObjeto::Chapa { chapa, .. } if chapa == c => Some(o.id),
                        _ => None,
                    }))
                }
                Item::Decoracao(d) => {
                    ids.extend(cena.objetos.iter().filter_map(|o| match o.referencia {
                        ReferenciaObjeto::Decoracao { malha } if malha == d => Some(o.id),
                        _ => None,
                    }))
                }
            }
        }
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// Caixa de seleção arrastada de `inicio` a `fim` (pixels). Da esquerda para a direita
    /// pega só o que está inteiro dentro; da direita para a esquerda, o que toca. Os
    /// candidatos dependem do contexto: móveis e decorações na raiz, chapas dentro de um
    /// móvel.
    pub fn selecionar_caixa(&mut self, inicio: (f64, f64), fim: (f64, f64), mods: Modificadores) {
        let candidatos = self.candidatos_da_caixa();
        let caixa = Retangulo::de_cantos(inicio, fim);
        let itens = selecionar_por_caixa(&caixa, fim.0 >= inicio.0, &candidatos);
        self.selecao
            .combinar(itens, ModoSelecao::dos_modificadores(mods));
    }

    fn candidatos_da_caixa(&mut self) -> Vec<Candidato> {
        let cena = self.cena();
        let camera = self.camera_vista();
        let (l, a) = self.viewport;
        let vp = camera.matriz_visao_projecao(l / a);
        let mut moveis: BTreeMap<Id<modelo::Movel>, Vec<ParteProjetada>> = BTreeMap::new();
        let mut candidatos = Vec::new();
        for o in &cena.objetos {
            // Os vértices e triângulos reais da malha (não a caixa envolvente do mundo).
            let parte = ParteProjetada::de_malha(&o.malha, &vp, l, a);
            match (o.referencia, self.selecao.contexto()) {
                (ReferenciaObjeto::Chapa { movel, .. }, Contexto::Raiz) => {
                    moveis.entry(movel).or_default().extend(parte);
                }
                (ReferenciaObjeto::Chapa { chapa, movel }, Contexto::Movel(atual)) => {
                    if movel == atual {
                        candidatos.push(Candidato {
                            item: Item::Chapa(chapa),
                            partes: parte.into_iter().collect(),
                        });
                    }
                }
                (ReferenciaObjeto::Decoracao { malha }, Contexto::Raiz) => {
                    candidatos.push(Candidato {
                        item: Item::Decoracao(malha),
                        partes: parte.into_iter().collect(),
                    });
                }
                (ReferenciaObjeto::Decoracao { .. }, Contexto::Movel(_)) => {}
            }
        }
        candidatos.extend(moveis.into_iter().map(|(m, partes)| Candidato {
            item: Item::Movel(m),
            partes,
        }));
        candidatos
    }

    // ------------------------------------------------------------ fita métrica

    /// Troca a ferramenta. A última mensagem ("Medida: …", "Desfeito: …") vale só até a
    /// troca: depois dela o rodapé volta a mostrar a dica da ferramenta.
    pub fn definir_ferramenta(&mut self, ferramenta: Ferramenta) {
        if ferramenta == self.ferramenta {
            return;
        }
        self.ferramenta = ferramenta;
        self.mensagem.clear();
        match ferramenta {
            Ferramenta::FitaMetrica => self.fita.ativar(),
            Ferramenta::Selecionar
            | Ferramenta::Orbitar
            | Ferramenta::Panoramica
            | Ferramenta::Zoom => self.fita.desativar(),
        }
    }

    /// O cursor andou sobre a vista (pixels): atualiza a atração da fita.
    pub fn fita_mover(&mut self, x: f64, y: f64) -> Option<Snap> {
        if !self.fita.ativa() {
            return None;
        }
        let cena = self.cena();
        let camera = self.camera_vista();
        let ctx = ContextoSnap {
            cena: &cena,
            camera: &camera,
            largura: self.viewport.0,
            altura: self.viewport.1,
            tolerancia_px: TOLERANCIA_PADRAO_PX * self.escala,
            origem_eixos: self.fita.ponto_inicial(),
        };
        let snap = achar_snap(&ctx, (x, y));
        self.fita.mover(snap);
        snap
    }

    fn fita_clicar(&mut self) {
        if let Some(m) = self.fita.clicar() {
            self.mensagem = format!("Medida: {}", m.texto());
            self.guias.push(m);
        }
    }

    pub fn fita_digitar(&mut self, c: char) {
        self.fita.digitar(c);
    }

    pub fn fita_apagar(&mut self) {
        self.fita.apagar();
    }

    /// A caixa de medida da barra de status mudou de texto.
    pub fn fita_definir_texto(&mut self, texto: &str) {
        self.fita.definir_texto(texto);
    }

    /// Enter na caixa de medida: aplica o valor digitado e guarda a linha-guia.
    pub fn fita_enter(&mut self) -> Result<Medicao, ErroFita> {
        match self.fita.confirmar_digitado() {
            Ok(m) => {
                self.mensagem = format!("Linha-guia: {}", m.texto());
                self.guias.push(m);
                Ok(m)
            }
            Err(e) => {
                self.mensagem = e.to_string();
                Err(e)
            }
        }
    }

    pub fn limpar_guias(&mut self) {
        self.guias.clear();
    }

    /// Texto da barra de status: o da fita enquanto ela está ativa, senão a última mensagem.
    pub fn status(&self) -> String {
        if self.ferramenta == Ferramenta::FitaMetrica {
            self.fita.status()
        } else {
            self.mensagem.clone()
        }
    }

    /// As linhas por cima da cena: guias guardadas, a medida em andamento e a marca do ponto
    /// atraído.
    pub fn anotacoes(&self) -> Vec<Linha3d> {
        let mut linhas: Vec<Linha3d> = self.guias.iter().map(Medicao::linha).collect();
        if let Some(l) = self.fita.linha_provisoria() {
            linhas.push(l);
        }
        if let Some(s) = self.fita.ultimo_snap().filter(|_| self.fita.ativa()) {
            let mm_por_px = self.camera.altura_visivel() / self.viewport.1;
            let r = mm_por_px * 7.0;
            let cor = match s.tipo {
                TipoSnap::PontoFinal => [20, 170, 60, 255],
                TipoSnap::PontoMedio => [0, 170, 190, 255],
                TipoSnap::Aresta => [220, 40, 40, 255],
                TipoSnap::Eixo(e) => e.cor(),
                TipoSnap::Face => [90, 90, 120, 255],
                TipoSnap::Piso => [130, 130, 130, 255],
            };
            for d in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
                let delta = vista3d::matematica::escalar(d, r);
                linhas.push(Linha3d {
                    a: vista3d::matematica::subtrair(s.ponto, delta),
                    b: add_ou(s.ponto, delta),
                    cor,
                });
            }
        }
        linhas
    }

    // ------------------------------------------------------------ importar

    /// Importa um modelo 3D como decoração: lê os bytes, guarda a cena importada na sessão e
    /// põe no projeto (por transação, desfazível) um recurso e um objeto de malha ao lado da
    /// obra existente. `recursos` dá os arquivos externos que o formato peça (`.bin`, `.mtl`).
    ///
    /// O hash do recurso é o SHA-256 do conteúdo que o pacote `arquivo` guarda
    /// ([`ArquivosDoRecurso::conteudo_no_arquivo`]: o arquivo principal, ou um pacote com ele e
    /// os externos lidos); a sessão guarda os bytes de todos
    /// ([`Sessao::arquivos_dos_recursos`]) para o programa entregá-los ao pacote `arquivo`.
    /// O `modelo` só guarda o *recurso* (hash, extensão, nome).
    pub fn importar_decoracao(
        &mut self,
        bytes: &[u8],
        nome_arquivo: &str,
        recursos: &dyn Recursos,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        let resultado = self.importar_decoracao_sem_mensagem(bytes, nome_arquivo, recursos);
        match &resultado {
            Ok(_) => self.mensagem = format!("Importado: {nome_arquivo}"),
            Err(e) => self.mensagem = format!("Não foi possível importar {nome_arquivo}: {e}"),
        }
        resultado
    }

    /// Texto para a barra de status (por exemplo, um erro de leitura de arquivo do programa).
    pub fn definir_mensagem(&mut self, mensagem: impl Into<String>) {
        self.mensagem = mensagem.into();
    }

    fn importar_decoracao_sem_mensagem(
        &mut self,
        bytes: &[u8],
        nome_arquivo: &str,
        recursos: &dyn Recursos,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        if self.somente_leitura {
            return Err(ErroImportar::SomenteLeitura);
        }
        let caminho = std::path::Path::new(nome_arquivo);
        let extensao = caminho.extension().and_then(|e| e.to_str());
        let formato = Formato::detectar(extensao, bytes).ok_or_else(|| {
            ErroImportar::Arquivo(ErroImportacao::FormatoDesconhecido {
                extensao: extensao.map(str::to_string),
            })
        })?;
        let registrador = Registrador {
            interno: recursos,
            lidos: RefCell::new(BTreeMap::new()),
        };
        let cena = ler_bytes(formato, bytes, &registrador, &Opcoes::default())
            .map_err(ErroImportar::Arquivo)?;
        let externos = registrador.lidos.into_inner();
        let arquivos = ArquivosDoRecurso {
            nome_arquivo: caminho.file_name().map_or_else(
                || nome_arquivo.to_string(),
                |n| n.to_string_lossy().into_owned(),
            ),
            extensao_do_formato: extensao_do_formato(formato).to_string(),
            principal: bytes.to_vec(),
            externos,
        };
        let extensao_recurso = arquivos.extensao_no_arquivo().to_string();
        let conteudo = arquivos.conteudo_no_arquivo();
        let hash = hash_sha256(&conteudo);
        let tamanho_no_arquivo = conteudo.len() as u64;
        drop(conteudo);
        let nome = caminho
            .file_stem()
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
            .unwrap_or("Decoração")
            .to_string();

        // Assentada no piso (z mínimo do modelo = 0) e ao lado da obra existente, pela caixa
        // do próprio modelo (um glTF centrado na origem não invade a obra nem afunda no piso).
        let obra = self.cena().caixa();
        let modelo = caixa_da_decoracao(&cena);
        let posicao = if modelo.e_vazia() {
            Transformacao::identidade()
        } else if obra.e_vazia() {
            Transformacao::translacao(0.0, 0.0, -modelo.min[2])
        } else {
            Transformacao::translacao(
                obra.max[0] + FOLGA_DA_IMPORTACAO - modelo.min[0],
                obra.min[1] - modelo.min[1],
                -modelo.min[2],
            )
        };

        let recurso_existente = self
            .projeto
            .recursos()
            .iter()
            .find(|(_, r)| r.hash == hash)
            .map(|(id, _)| id);
        let ambiente_existente = self
            .projeto
            .ambientes()
            .iter()
            .min_by_key(|(_, a)| a.ordem)
            .map(|(id, _)| id);
        let nome_original = nome_arquivo.to_string();
        if recurso_existente.is_none() {
            self.conferir_limites_de_decoracao(&arquivos.nome_arquivo, tamanho_no_arquivo)?;
        }

        let (resultado, registro) = self
            .projeto
            .transacao(&format!("Importar {nome}"), |tx| {
                let recurso = match recurso_existente {
                    Some(id) => id,
                    None => tx.inserir(Recurso {
                        hash: hash.clone(),
                        extensao: extensao_recurso.to_string(),
                        nome_original: nome_original.clone(),
                    }),
                };
                let ambiente = match ambiente_existente {
                    Some(id) => id,
                    None => tx.inserir(Ambiente {
                        nome: "Ambiente 1".into(),
                        pe_direito: 2700.0,
                        ordem: 0,
                        nivel: None,
                        etiquetas: vec![],
                    }),
                };
                let malha = tx.inserir(ObjetoMalha {
                    ambiente,
                    recurso,
                    nome: nome.clone(),
                    posicao,
                    dicas: None,
                    etiquetas: vec![],
                });
                Ok((malha, recurso))
            })
            .map_err(ErroImportar::Projeto)?;
        let (malha, recurso) = resultado;
        self.registrar_aplicado(&registro);
        self.historico.registrar(registro);
        // Mesmo hash = mesmo conteúdo (principal e externos): a cena lida é a mesma, e a que já
        // está na sessão (talvez a que o refazer vai reinserir) fica como está.
        self.importadas.entry(recurso).or_insert(cena);
        self.arquivos.entry(hash).or_insert(arquivos);
        self.invalidar_cena();
        self.selecao.selecionar_so(Item::Decoracao(malha));
        self.mensagem = format!("Importado: {nome_arquivo}");
        Ok(malha)
    }

    // ------------------------------------------------------------ arquivo

    /// Define o que o arquivo do projeto aceita de decorações; importar o que passar disso é
    /// recusado com uma mensagem que diz quanto é o limite. `None` não recusa nada.
    pub fn definir_limites_de_decoracao(&mut self, limites: Option<LimitesDeDecoracao>) {
        self.limites_de_decoracao = limites;
    }

    /// Diz à sessão quanto o arquivo retém de cada recurso (por hash): o `Documento` guarda na
    /// memória tudo o que recebeu, inclusive importações desfeitas, e conta isso no total.
    pub fn definir_retidos_no_arquivo(&mut self, retidos: BTreeMap<String, u64>) {
        self.retidos_no_arquivo = retidos;
    }

    /// O conteúdo gravado de uma decoração nova (`tamanho` bytes) cabe no arquivo? A soma conta
    /// as decorações que a tabela `recursos` do projeto cita agora e as que o arquivo retém
    /// ([`Sessao::definir_retidos_no_arquivo`]), cada hash uma vez.
    fn conferir_limites_de_decoracao(&self, nome: &str, tamanho: u64) -> Result<(), ErroImportar> {
        let Some(limites) = self.limites_de_decoracao else {
            return Ok(());
        };
        if tamanho > limites.por_decoracao {
            return Err(ErroImportar::DecoracaoGrande {
                nome: nome.to_string(),
                tamanho,
                limite: limites.por_decoracao,
            });
        }
        let citados: std::collections::BTreeSet<&str> = self
            .projeto
            .recursos()
            .iter()
            .map(|(_, r)| r.hash.as_str())
            .collect();
        let tamanho_de = |hash: &str| {
            self.retidos_no_arquivo
                .get(hash)
                .copied()
                .or_else(|| {
                    self.arquivos
                        .get(hash)
                        .map(ArquivosDoRecurso::tamanho_no_arquivo)
                })
                .unwrap_or(0)
        };
        let em_uso: u64 = citados.iter().map(|h| tamanho_de(h)).sum();
        let retidas_sem_uso: u64 = self
            .retidos_no_arquivo
            .iter()
            .filter(|(h, _)| !citados.contains(h.as_str()))
            .map(|(_, n)| *n)
            .sum();
        let presente = em_uso.saturating_add(retidas_sem_uso);
        if presente.saturating_add(tamanho) > limites.total {
            return Err(ErroImportar::DecoracoesPassamDoTotal {
                nome: nome.to_string(),
                tamanho,
                presente,
                limite: limites.total,
                retidas_sem_uso,
            });
        }
        Ok(())
    }

    /// Anota um registro **efetivamente aplicado** ao projeto (transação, desfazer ou refazer)
    /// para o programa entregá-lo ao pacote `arquivo` e marca o projeto como alterado.
    fn registrar_aplicado(&mut self, registro: &Registro) {
        if registro.e_vazio() {
            return;
        }
        self.registros_aplicados.push(registro.clone());
        self.versao_do_projeto += 1;
    }

    /// Esvazia e devolve a fila dos registros aplicados desde a última chamada, na ordem em
    /// que foram aplicados: cada transação, cada desfazer e cada refazer. O programa os
    /// entrega, um a um, ao arquivo (`Documento::registrar`), depois dos conteúdos dos
    /// recursos novos ([`Sessao::arquivos_dos_recursos`]).
    pub fn tomar_registros(&mut self) -> Vec<Registro> {
        std::mem::take(&mut self.registros_aplicados)
    }

    /// Há registros na fila ainda não tomados.
    pub fn tem_registros_pendentes(&self) -> bool {
        !self.registros_aplicados.is_empty()
    }

    /// Se o projeto mudou desde a última gravação ([`Sessao::marcar_como_salvo`]) ou desde que
    /// a sessão foi criada. Desfazer e refazer contam como mudança, mesmo quando voltam ao
    /// estado gravado (o arquivo não compara estados).
    pub fn alterado(&self) -> bool {
        self.versao_do_projeto != self.versao_salva
    }

    /// O projeto como está agora é o que está no arquivo.
    pub fn marcar_como_salvo(&mut self) {
        self.versao_salva = self.versao_do_projeto;
    }

    /// Marca o projeto como alterado sem registro novo (por exemplo, uma recuperação aplicada
    /// ao abrir: o projeto já difere do arquivo).
    pub fn marcar_como_alterado(&mut self) {
        self.versao_do_projeto += 1;
    }

    /// Projeto aberto só para leitura: importar, desfazer e refazer são recusados.
    pub fn definir_somente_leitura(&mut self, somente_leitura: bool) {
        self.somente_leitura = somente_leitura;
    }

    pub fn somente_leitura(&self) -> bool {
        self.somente_leitura
    }

    // ------------------------------------------------------------ desfazer

    pub fn pode_desfazer(&self) -> bool {
        !self.somente_leitura && self.historico.pode_desfazer()
    }

    pub fn pode_refazer(&self) -> bool {
        !self.somente_leitura && self.historico.pode_refazer()
    }

    /// Desfaz o último passo do projeto. Devolve o nome do passo, se havia.
    pub fn desfazer(&mut self) -> Option<String> {
        self.passo_do_historico(false)
    }

    /// Refaz o último passo desfeito. Devolve o nome do passo, se havia.
    pub fn refazer(&mut self) -> Option<String> {
        self.passo_do_historico(true)
    }

    /// **O único lugar** que chama `Historico::desfazer/refazer`. Devolvem
    /// `Result<Option<Registro>, Erro>`; o nome do passo é `Registro::nome`.
    fn passo_do_historico(&mut self, refazer: bool) -> Option<String> {
        if self.somente_leitura {
            return None;
        }
        let resultado = if refazer {
            self.historico.refazer(&mut self.projeto)
        } else {
            self.historico.desfazer(&mut self.projeto)
        };
        let nome: Option<String> = match resultado {
            Ok(registro) => registro.map(|r| {
                self.registrar_aplicado(&r);
                r.nome
            }),
            Err(e) => {
                self.mensagem = format!(
                    "Não foi possível {}: {e}",
                    if refazer { "refazer" } else { "desfazer" }
                );
                return None;
            }
        };
        if let Some(n) = &nome {
            self.mensagem = format!("{}: {n}", if refazer { "Refeito" } else { "Desfeito" });
            self.invalidar_cena();
            let projeto = &self.projeto;
            self.selecao.manter_so(|i| match i {
                Item::Movel(m) => projeto.moveis().contem(m),
                Item::Chapa(c) => projeto.chapas().contem(c),
                Item::Decoracao(d) => projeto.malhas().contem(d),
            });
        }
        nome
    }
}
