//! O que a planta mostra: o **desenho livre** (o que se edita) ou uma **vista gerada** do modelo
//! (planta, elevação, corte, detalhe de móvel), escolhida num seletor.
//!
//! # A vista gerada é de leitura, o desenho livre é de edição
//!
//! A vista gerada vem de `cad2d::vistas` e **nunca é gravada** no projeto: é recalculada quando o
//! modelo muda e desenhada **atrás** do desenho livre. Ela é **somente leitura**: não se seleciona,
//! não se apaga, não se arrasta uma alça dela (editar um objeto gerado seria editar o modelo, que
//! se faz pelas ferramentas de construção, `PAREDE` e `ABERTURA`, e pelo painel). O que se desenha
//! com `LINE`, `CIRCLE`, `DIM`... cai no desenho livre, **por cima** da vista gerada, e **captura**
//! pontos nela (ponta de parede, meio de abertura...), de modo que se cota e se anota sobre o
//! gerado. As cotas automáticas da vista gerada já vêm dela.
//!
//! # Cache
//!
//! A exibição, a fonte de captura e o índice de cada lado ficam em cache, refeitos só quando o
//! `Mundo::versao`, o contador de mudanças da própria planta ou o seletor mudam. Mover o mouse,
//! dar zoom e arrastar não refazem nada disso.

use std::collections::BTreeMap;
use std::sync::Arc;

use cad2d::captura::FonteDeCaptura;
use cad2d::exibicao::{Exibicao, OpcoesExibicao, mm_por_unidade};
use cad2d::indice::IndiceEntidades;
use cad2d::vistas::camadas;
use cad2d::vistas::{
    Escopo, Olhar, ParametrosVista, gerar_corte, gerar_detalhe_do_movel, gerar_elevacao,
    gerar_paginacao_de_piso, gerar_planta_com_caixas_p99, gerar_planta_de_forro,
};
use modelo::{
    Abertura, Desenho2D, Eletroduto, Entidade2D, Escada, EstadoDoEletroduto, Id, Laje, Movel,
    ObjetoMalha, Parede, Pilar, Ponto, Ponto2D, PontoPlanta, Projeto, Uuid, Viga,
};

use crate::selecao::Item;

use super::alvo::{AlvoDaEdicao, gerada_da_vista, montar_do_alvo};
use super::{Mundo, Planta};

/// Uma direção da bússola da planta (Norte = +Y do desenho).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cardinal {
    Norte,
    Sul,
    Leste,
    Oeste,
}

impl Cardinal {
    pub const TODOS: [Cardinal; 4] = [
        Cardinal::Norte,
        Cardinal::Sul,
        Cardinal::Leste,
        Cardinal::Oeste,
    ];

    /// O vetor da direção no desenho.
    pub fn vetor(self) -> (f64, f64) {
        match self {
            Cardinal::Norte => (0.0, 1.0),
            Cardinal::Sul => (0.0, -1.0),
            Cardinal::Leste => (1.0, 0.0),
            Cardinal::Oeste => (-1.0, 0.0),
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            Cardinal::Norte => "Norte",
            Cardinal::Sul => "Sul",
            Cardinal::Leste => "Leste",
            Cardinal::Oeste => "Oeste",
        }
    }
}

/// O que o seletor da planta mostra além do desenho livre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum QueMostrar {
    /// Só o desenho livre.
    Desenho,
    /// A planta gerada do escopo, com o desenho livre por cima.
    Planta(Escopo),
    /// A elevação de uma parede, **olhando para** `olhando_para` (Elevação Norte = o observador
    /// olha para o norte; vê a face da parede que está virada para o sul).
    Elevacao {
        parede: Id<Parede>,
        olhando_para: Cardinal,
    },
    /// O corte pelo plano que passa por `de` e `ate`.
    Corte {
        escopo: Escopo,
        de: Ponto2D,
        ate: Ponto2D,
        olhar: Olhar,
    },
    /// O detalhe de um móvel (frontal, superior e lateral).
    Detalhe(Id<Movel>),
    /// A planta de forro do escopo (B5): contorno dos cômodos, forro e altura.
    PlantaDeForro(Escopo),
    /// A paginação de piso do escopo (B5): grade de módulos `largura` x `altura`, em mm.
    PaginacaoDePiso {
        escopo: Escopo,
        largura: f64,
        altura: f64,
    },
}

impl QueMostrar {
    /// O texto do seletor.
    pub fn rotulo(&self) -> String {
        match self {
            QueMostrar::Desenho => "Desenho livre".to_owned(),
            QueMostrar::Planta(_) => "Planta".to_owned(),
            QueMostrar::Elevacao { olhando_para, .. } => {
                format!("Elevação {}", olhando_para.nome())
            }
            QueMostrar::Corte { .. } => "Corte".to_owned(),
            QueMostrar::Detalhe(_) => "Detalhe do móvel".to_owned(),
            QueMostrar::PlantaDeForro(_) => "Planta de forro".to_owned(),
            QueMostrar::PaginacaoDePiso { .. } => "Paginação de piso".to_owned(),
        }
    }

    pub fn e_gerada(&self) -> bool {
        !matches!(self, QueMostrar::Desenho)
    }

    /// A vista aceita edição (desenhar, editar, construir)? Só o desenho livre e a planta: o
    /// desenho livre e o modelo usam as coordenadas da **planta**, e a elevação, o corte e o
    /// detalhe usam outras (x ao longo da parede, y = altura...). Nelas a planta é somente
    /// leitura e o desenho livre não aparece.
    pub fn permite_edicao(&self) -> bool {
        matches!(self, QueMostrar::Desenho | QueMostrar::Planta(_))
    }
}

/// Qual `Olhar` dá a elevação "olhando para" `para`: o observador olha para o lado esquerdo do
/// eixo da parede (`+n`, a normal à esquerda) ou para o direito. `None` se a parede é paralela à
/// direção (a elevação por esse lado não existe: o observador olharia ao longo da parede).
pub fn olhar_da_elevacao(inicio: PontoPlanta, fim: PontoPlanta, para: Cardinal) -> Option<Olhar> {
    let (dx, dy) = (fim.x - inicio.x, fim.y - inicio.y);
    let c = dx.hypot(dy);
    if !(c.is_finite() && c > 0.0) {
        return None;
    }
    let (nx, ny) = (-dy / c, dx / c);
    let (vx, vy) = para.vetor();
    let d = nx * vx + ny * vy;
    if d.abs() < 1e-6 {
        None
    } else if d > 0.0 {
        Some(Olhar::ParaEsquerda)
    } else {
        Some(Olhar::ParaDireita)
    }
}

/// A vista gerada, pronta para desenhar e capturar.
#[derive(Clone, Debug)]
pub(super) struct VistaGeradaPronta {
    pub exibicao: Arc<Exibicao>,
    pub fonte: Arc<FonteDeCaptura>,
    pub avisos: Vec<String>,
    /// Os objetos do modelo que a vista mostra, por entidade (para selecionar clicando).
    pub objetos: Arc<ObjetosDaVista>,
    /// Qual objeto do modelo gerou cada entidade da vista (só a planta tem; ver `Vista::origens`).
    pub origens: Arc<BTreeMap<Id<Entidade2D>, Uuid>>,
}

/// Os objetos do modelo que a vista gerada mostra. Cotas e textos não contam: uma cota de parede
/// é do parede só como anotação, e não deve selecioná-la nem entrar na janela dela.
#[derive(Clone, Debug, Default)]
pub(super) struct ObjetosDaVista {
    /// Entidade (de cima para baixo não importa aqui) -> o objeto do modelo que a gerou.
    pub por_entidade: BTreeMap<Id<Entidade2D>, Uuid>,
    /// Objeto -> todas as entidades dele que a vista desenha.
    pub entidades: BTreeMap<Uuid, Vec<Id<Entidade2D>>>,
}

impl ObjetosDaVista {
    fn do_exibicao(exibicao: &Exibicao, origens: &BTreeMap<Id<Entidade2D>, Uuid>) -> Self {
        let mut objetos = ObjetosDaVista::default();
        for p in &exibicao.primitivas {
            let Some(id) = p.origem else { continue };
            if p.camada.as_ref() == camadas::COTA || p.camada.as_ref() == camadas::TEXTO {
                continue;
            }
            let Some(uuid) = origens.get(&id).copied() else {
                continue;
            };
            if objetos.por_entidade.insert(id, uuid).is_none() {
                objetos.entidades.entry(uuid).or_default().push(id);
            }
        }
        objetos
    }
}

/// O objeto do modelo com este `uuid`, como item da seleção (`None` se o projeto não tem objeto
/// assim).
pub(crate) fn item_do_modelo(projeto: &Projeto, uuid: Uuid) -> Option<Item> {
    let parede: Id<Parede> = Id::de_uuid(uuid);
    if projeto.paredes().contem(parede) {
        return Some(Item::Parede(parede));
    }
    let abertura: Id<Abertura> = Id::de_uuid(uuid);
    if projeto.aberturas().contem(abertura) {
        return Some(Item::Abertura(abertura));
    }
    let movel: Id<Movel> = Id::de_uuid(uuid);
    if projeto.moveis().contem(movel) {
        return Some(Item::Movel(movel));
    }
    let pilar: Id<Pilar> = Id::de_uuid(uuid);
    if projeto.pilares().contem(pilar) {
        return Some(Item::Pilar(pilar));
    }
    let viga: Id<Viga> = Id::de_uuid(uuid);
    if projeto.vigas().contem(viga) {
        return Some(Item::Viga(viga));
    }
    let laje: Id<Laje> = Id::de_uuid(uuid);
    if projeto.lajes().contem(laje) {
        return Some(Item::Laje(laje));
    }
    let escada: Id<Escada> = Id::de_uuid(uuid);
    if projeto.escadas().contem(escada) {
        return Some(Item::Escada(escada));
    }
    let ponto: Id<Ponto> = Id::de_uuid(uuid);
    if projeto.pontos().contem(ponto) {
        return Some(Item::Ponto(ponto));
    }
    // Eletroduto recusado (apagado) não é item: a planta não o desenha e não o seleciona (E6a).
    let eletroduto: Id<Eletroduto> = Id::de_uuid(uuid);
    if projeto
        .eletrodutos()
        .obter(eletroduto)
        .is_some_and(|e| e.estado != EstadoDoEletroduto::Recusado)
    {
        return Some(Item::Eletroduto(eletroduto));
    }
    // Eletrodoméstico gerado por código (PR 6): o símbolo da planta é do próprio objeto.
    let malha: Id<ObjetoMalha> = Id::de_uuid(uuid);
    if projeto
        .malhas()
        .obter(malha)
        .is_some_and(|objeto| objeto.parametrico.is_some())
    {
        return Some(Item::Decoracao(malha));
    }
    None
}

/// O desenho livre em cache.
#[derive(Clone, Debug)]
pub(super) struct DesenhoEmCache {
    pub exibicao: Arc<Exibicao>,
    pub fonte: Arc<FonteDeCaptura>,
    pub indice: Arc<IndiceEntidades>,
    pub mm_por_unidade: f64,
    /// O desenho livre religado às posições atuais do projeto (cotas ligadas a objetos), se ele tem
    /// alguma. A exibição, a fonte e o índice saem dele quando existe.
    pub religado: Option<Arc<modelo::Documento2D>>,
}

pub(super) type ChaveLivre = (Option<Id<Desenho2D>>, u64, u64);
/// A vista gerada depende do que mostra, da versão do projeto, das mudanças da planta e da geração
/// das caixas P99 (ver [`Mundo::geracao_caixas`]).
pub(super) type ChaveGerada = (QueMostrar, u64, u64, u64, Option<modelo::ConteudoDaPlanta>);

/// O escopo cujos desenhos de referência a vista mostra por trás (R8). Só a planta, o forro e a
/// paginação de piso: as coordenadas delas são as da planta. Elevação, corte e detalhe não mostram.
pub(super) fn escopo_da_referencia(que: QueMostrar) -> Option<Escopo> {
    match que {
        QueMostrar::Planta(escopo)
        | QueMostrar::PlantaDeForro(escopo)
        | QueMostrar::PaginacaoDePiso { escopo, .. } => Some(escopo),
        _ => None,
    }
}

/// As primitivas dos desenhos de referência do projeto: os de ambiente (o DWG importado pela
/// "Conferir planta" e o terreno), que já estão na coordenada da planta, e só os dos ambientes do
/// `escopo` (R8: o DWG de outro nível não entra na planta).
pub(super) fn referencias_do_projeto(projeto: &Projeto, escopo: Escopo) -> Exibicao {
    let mut exibicao = Exibicao::nova();
    for (_, d) in projeto.desenhos().iter() {
        let modelo::DonoDesenho::Ambiente { ambiente } = d.dono else {
            continue;
        };
        let Some(amb) = projeto.ambientes().obter(ambiente) else {
            continue;
        };
        let no_escopo = match escopo {
            Escopo::Ambiente(a) => ambiente == a,
            Escopo::Nivel(n) => amb.nivel == n,
            Escopo::Predio => false,
        };
        if no_escopo {
            let doc = Exibicao::montar(&d.documento, &OpcoesExibicao::default());
            exibicao.primitivas.extend(doc.primitivas);
        }
    }
    exibicao
}

/// Gera a vista do que o seletor pede. `Err` é o motivo (em português) de não haver vista.
pub(super) fn gerar(
    projeto: &Projeto,
    que: QueMostrar,
    caixas_p99: &BTreeMap<Id<ObjetoMalha>, [f64; 6]>,
    instalacoes: Option<modelo::ConteudoDaPlanta>,
) -> Result<VistaGeradaPronta, String> {
    let parametros = ParametrosVista::default();
    let vista = match que {
        QueMostrar::Desenho => return Err("O seletor está em desenho livre.".to_owned()),
        QueMostrar::Planta(escopo) => {
            let da_planta = ParametrosVista {
                legenda: None,
                instalacoes,
                ..ParametrosVista::default()
            };
            gerar_planta_com_caixas_p99(projeto, escopo, &da_planta, caixas_p99)
        }
        QueMostrar::Elevacao {
            parede,
            olhando_para,
        } => {
            let p = projeto
                .obter(parede)
                .ok_or_else(|| "A parede da elevação não existe mais.".to_owned())?;
            let olhar = olhar_da_elevacao(p.inicio, p.fim, olhando_para).ok_or_else(|| {
                format!(
                    "A parede é paralela à direção {}: olhe por outro lado.",
                    olhando_para.nome()
                )
            })?;
            gerar_elevacao(projeto, parede, olhar, &parametros)
        }
        QueMostrar::Corte {
            escopo,
            de,
            ate,
            olhar,
        } => gerar_corte(
            projeto,
            escopo,
            PontoPlanta { x: de.x, y: de.y },
            PontoPlanta { x: ate.x, y: ate.y },
            olhar,
            &parametros,
        ),
        QueMostrar::Detalhe(movel) => gerar_detalhe_do_movel(projeto, movel, &parametros),
        QueMostrar::PlantaDeForro(escopo) => gerar_planta_de_forro(projeto, escopo, &parametros),
        QueMostrar::PaginacaoDePiso {
            escopo,
            largura,
            altura,
        } => gerar_paginacao_de_piso(projeto, escopo, largura, altura, &parametros),
    };
    let opcoes = OpcoesExibicao::default();
    let exibicao = Exibicao::montar(&vista.documento, &opcoes);
    let fonte = FonteDeCaptura::do_modelo(&vista.documento);
    let objetos = ObjetosDaVista::do_exibicao(&exibicao, &vista.origens);
    let mut avisos: Vec<String> = vista.avisos.iter().map(|a| a.mensagem.clone()).collect();
    avisos.extend(exibicao.avisos.iter().cloned());
    let origens = match que {
        QueMostrar::Planta(_) => vista.origens.clone(),
        _ => BTreeMap::new(),
    };
    Ok(VistaGeradaPronta {
        exibicao: Arc::new(exibicao),
        fonte: Arc::new(fonte),
        avisos,
        objetos: Arc::new(objetos),
        origens: Arc::new(origens),
    })
}

/// O desenho de referência a mostrar por trás da vista gerada, se ele está ligado (`REF`) e a
/// vista é a planta ou outra vista gerada do desenho livre. Só para desenhar: não entra na
/// captura, na mira nem na seleção (que são da vista gerada).
impl Planta {
    pub(super) fn referencia_visivel(&self) -> Option<Arc<Exibicao>> {
        let escopo = escopo_da_referencia(self.que_mostrar)?;
        if !(self.mostrar_referencias && self.alvo.e_livre()) {
            return None;
        }
        self.cache_referencia
            .as_ref()
            .filter(|((_, e), _)| *e == escopo)
            .map(|(_, r)| Arc::clone(r))
    }
}

/// Monta o cache do desenho livre. Mostra o desenho religado às posições atuais do projeto quando
/// ele tem cotas ligadas a objetos (ver [`religado_do_desenho`]).
pub(super) fn montar_livre(projeto: &Projeto, desenho: Option<Id<Desenho2D>>) -> DesenhoEmCache {
    let Some(d) = desenho.and_then(|id| projeto.desenhos().obter(id)) else {
        let vazio = modelo::Documento2D::novo();
        return DesenhoEmCache {
            exibicao: Arc::new(Exibicao::nova()),
            fonte: Arc::new(FonteDeCaptura::do_modelo(&vazio)),
            indice: Arc::new(IndiceEntidades::novo(&vazio)),
            mm_por_unidade: 1.0,
            religado: None,
        };
    };
    let religado = religado_do_desenho(projeto, d).map(Arc::new);
    let doc: &modelo::Documento2D = religado.as_deref().unwrap_or(&d.documento);
    DesenhoEmCache {
        exibicao: Arc::new(Exibicao::montar(doc, &OpcoesExibicao::default())),
        fonte: Arc::new(FonteDeCaptura::do_modelo(doc)),
        indice: Arc::new(IndiceEntidades::novo(doc)),
        mm_por_unidade: mm_por_unidade(doc.unidade),
        religado,
    }
}

/// O desenho livre religado às posições atuais do projeto. O do projeto (dono projeto, origem livre)
/// pelo `desenho_livre_religado`; o de uma vista, com cota ligada a objeto, pelo desenho livre que a
/// prancha leva. `None` para os outros (ambiente, papel) e quando nada muda.
fn religado_do_desenho(projeto: &Projeto, d: &Desenho2D) -> Option<modelo::Documento2D> {
    match &d.dono {
        modelo::DonoDesenho::Projeto if d.origem == modelo::OrigemDesenho::Livre => {
            cad2d::vistas::desenho_livre_religado(projeto, &d.documento)
        }
        modelo::DonoDesenho::Vista { vista } if tem_cota_ligada_a_objeto(&d.documento) => {
            cad2d::prancha::gerar_documentos_da_vista(
                projeto,
                *vista,
                cad2d::vistas::LimitesDaVista::default(),
            )
            .livre
        }
        _ => None,
    }
}

/// Alguma cota do documento tem uma ponta ligada a um objeto do projeto?
fn tem_cota_ligada_a_objeto(doc: &modelo::Documento2D) -> bool {
    doc.modelo.iter().any(|e| match &e.forma {
        modelo::Forma2D::Cota(c) => (0..c.ligacoes.len())
            .any(|p| cad2d::edicao::ligacao::ponta_ligada_a_objeto(c, p).is_some()),
        _ => false,
    })
}

impl Planta {
    /// O documento do desenho livre que a tela mostra: o religado às posições atuais do projeto (o
    /// do cache, quando existe), senão o gravado. Alças, prévias, seleção e captura leem este.
    pub(super) fn documento_livre<'a>(
        &'a self,
        projeto: &'a Projeto,
    ) -> Option<&'a modelo::Documento2D> {
        if let Some((_, c)) = &self.cache_livre
            && let Some(religado) = &c.religado
        {
            return Some(religado.as_ref());
        }
        let id = self.desenho_livre(projeto)?;
        projeto.desenhos().obter(id).map(|d| &d.documento)
    }

    /// O desenho livre que se edita: o escolhido no seletor, ou o primeiro desenho livre do projeto (dono projeto e
    /// origem `Livre`) por `Id`. As vistas de corte não entram aqui: só se abrem pelo seletor.
    /// `None` se o projeto não tem desenho livre (o primeiro comando de criação cria um) ou
    /// se a vista na tela não aceita edição ([`QueMostrar::permite_edicao`]): há **um** desenho
    /// livre só, em coordenadas da planta, e ele só aparece (e só se edita) com o desenho livre
    /// ou a planta na tela.
    pub fn desenho_livre(&self, projeto: &Projeto) -> Option<Id<Desenho2D>> {
        match self.alvo {
            AlvoDaEdicao::Livre => {}
            AlvoDaEdicao::Papel { desenho, .. } => {
                return projeto.desenhos().contem(desenho).then_some(desenho);
            }
            AlvoDaEdicao::Vista { vista, .. } => {
                return projeto.vista().desenho_da_vista(vista).map(|(id, _)| id);
            }
        }
        if !self.que_mostrar.permite_edicao() {
            return None;
        }
        if let Some(id) = self
            .desenho_escolhido
            .filter(|id| projeto.desenhos().contem(*id))
        {
            return Some(id);
        }
        // O primeiro desenho livre por `Id` (ordem determinística). As vistas de corte (origem `VistaDeCorte`)
        // ficam de fora: só o seletor da Planta as abre.
        projeto
            .desenhos()
            .iter()
            .find(|(_, d)| {
                matches!(d.dono, modelo::DonoDesenho::Projeto)
                    && d.origem == modelo::OrigemDesenho::Livre
            })
            .map(|(id, _)| id)
    }

    /// Escolhe outro desenho para editar: uma vista de corte gravada, ou `None` para o desenho livre.
    pub fn escolher_desenho(&mut self, desenho: Option<Id<Desenho2D>>) {
        self.desenho_escolhido = desenho;
        self.invalidar();
    }

    /// Troca o desenho que se edita (`None` = o desenho livre). Pedir uma vista de corte mostra o desenho
    /// (`QueMostrar::Desenho`). Enquadra só se o desenho que se edita ou a vista mudaram: escolher o que já se
    /// edita não mexe no zoom. Compara o desenho que se edita, não a escolha: depois de um comando, a escolha
    /// vira `Some(livre)` e o desenho é o mesmo.
    pub fn trocar_desenho(&mut self, mundo: &Mundo<'_>, desenho: Option<Id<Desenho2D>>) {
        let antes = self.desenho_livre(mundo.projeto);
        let que = self.que_mostrar();
        if desenho.is_some() {
            self.mostrar(QueMostrar::Desenho);
        }
        self.escolher_desenho(desenho);
        self.largar_edicao_se_mudou(mundo.projeto, antes);
        if self.desenho_livre(mundo.projeto) != antes || self.que_mostrar() != que {
            self.enquadrar_tudo(mundo);
        }
    }

    /// Larga a edição em andamento quando o desenho que se edita muda de `antes` para `depois` (o que
    /// [`desenho_livre`](Self::desenho_livre) devolve antes e depois da troca; `None` = sem desenho).
    /// Regra: se os dois são iguais, não faz nada. Senão, larga quando um dos dois é uma vista de corte, ou
    /// quando os dois existem (desenho livre e outro desenho). Nos outros casos, em que um lado é `None` e o
    /// outro é o desenho livre, o comando continua.
    pub(super) fn largar_edicao_se_mudou(
        &mut self,
        projeto: &Projeto,
        antes: Option<Id<Desenho2D>>,
    ) {
        let depois = self.desenho_livre(projeto);
        if antes == depois {
            return;
        }
        let e_vista_de_corte = |id: Option<Id<Desenho2D>>| {
            id.and_then(|i| projeto.desenhos().obter(i))
                .is_some_and(|d| d.origem == modelo::OrigemDesenho::VistaDeCorte)
        };
        if e_vista_de_corte(antes)
            || e_vista_de_corte(depois)
            || (antes.is_some() && depois.is_some())
        {
            self.largar_edicao();
            self.invalidar();
            self.linha.pedir("Comando:");
        }
    }

    /// O desenho escolhido com [`escolher_desenho`](Self::escolher_desenho), se foi escolhido um (`None` = o
    /// desenho livre).
    pub fn desenho_escolhido(&self) -> Option<Id<Desenho2D>> {
        self.desenho_escolhido
    }

    /// As vistas 2D do corte 3D gravadas no projeto, na ordem do nome (e do identificador, em caso de empate). É o
    /// que o seletor da Planta lista depois do desenho livre.
    pub fn vistas_de_corte(projeto: &Projeto) -> Vec<(Id<Desenho2D>, String)> {
        let mut vistas: Vec<(Id<Desenho2D>, String)> = projeto
            .desenhos()
            .iter()
            .filter(|(_, d)| d.origem == modelo::OrigemDesenho::VistaDeCorte)
            .map(|(id, d)| (id, d.nome.clone()))
            .collect();
        vistas.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.uuid().cmp(&b.0.uuid())));
        vistas
    }

    /// O que o seletor mostra.
    pub fn que_mostrar(&self) -> QueMostrar {
        self.que_mostrar
    }

    /// Muda o que o seletor mostra. Pedir uma vista, mesmo a que já está na tela, encerra a volta
    /// ao nível desfeito: foi a pessoa que escolheu. Não enquadra sozinho: [`Planta::enquadrar_tudo`].
    ///
    /// A vista de corte é escolhida no seletor e não fica por cima da planta: pedir qualquer vista
    /// que não seja o desenho tira a escolha, e o desenho livre volta a ser o primeiro do projeto.
    /// Pedir o desenho mantém a escolha.
    pub fn mostrar(&mut self, que: QueMostrar) {
        self.niveis_que_sumiram.clear();
        if que != QueMostrar::Desenho {
            self.desenho_escolhido = None;
        }
        self.trocar_vista(que);
    }

    /// A troca de vista em si, sem mexer na pilha de níveis desfeitos (quem a usa é a própria volta).
    pub(super) fn trocar_vista(&mut self, que: QueMostrar) {
        if self.que_mostrar != que {
            self.que_mostrar = que;
            self.cache_gerada = None;
        }
        self.conferir_escopo_do_ligar();
    }

    /// Joga fora os caches (use depois de mudar o projeto por fora da planta e sem subir
    /// `Mundo::versao`).
    pub fn invalidar(&mut self) {
        self.cache_livre = None;
        self.cache_gerada = None;
    }

    /// Refaz os caches que perderam a validade. Devolve o aviso da vista gerada, se ela falhou.
    pub(super) fn garantir_caches(&mut self, mundo: &Mundo<'_>) {
        let desenho = self.desenho_livre(mundo.projeto);
        let chave: ChaveLivre = (desenho, mundo.versao, self.mudancas);
        if self.cache_livre.as_ref().is_none_or(|(c, _)| *c != chave) {
            self.cache_livre = Some((chave, montar_do_alvo(mundo.projeto, self.alvo, desenho)));
            self.reconstrucoes_do_cache += 1;
        }
        if let AlvoDaEdicao::Vista { vista, .. } = self.alvo {
            // Editando uma vista: o gerado dela é o fundo (e captura pontos).
            let chave: ChaveGerada = (
                self.que_mostrar,
                mundo.versao,
                self.mudancas,
                mundo.geracao_caixas,
                None,
            );
            if self.cache_gerada.as_ref().is_none_or(|(c, _)| *c != chave) {
                let v = gerada_da_vista(mundo.projeto, vista);
                self.erro_da_vista = v.as_ref().err().cloned();
                self.cache_gerada = v.ok().map(|v| (chave, v));
            }
        } else if self.que_mostrar.e_gerada() && self.alvo.e_livre() {
            let instalacoes = match self.que_mostrar {
                QueMostrar::Planta(_) => self.instalacoes(mundo.projeto).conteudo(),
                _ => None,
            };
            let chave: ChaveGerada = (
                self.que_mostrar,
                mundo.versao,
                self.mudancas,
                mundo.geracao_caixas,
                instalacoes,
            );
            if self.cache_gerada.as_ref().is_none_or(|(c, _)| *c != chave) {
                let v = gerar(
                    mundo.projeto,
                    self.que_mostrar,
                    &mundo.caixas_p99,
                    instalacoes,
                );
                self.erro_da_vista = v.as_ref().err().cloned();
                self.cache_gerada = v.ok().map(|v| (chave, v));
                self.reconstrucoes_da_vista_gerada += 1;
            }
        } else {
            self.cache_gerada = None;
            self.erro_da_vista = None;
        }
        if self.mostrar_referencias
            && self.alvo.e_livre()
            && let Some(escopo) = escopo_da_referencia(self.que_mostrar)
            && self
                .cache_referencia
                .as_ref()
                .is_none_or(|(chave, _)| *chave != (mundo.versao, escopo))
        {
            let r = referencias_do_projeto(mundo.projeto, escopo);
            self.cache_referencia = Some(((mundo.versao, escopo), Arc::new(r)));
        }
    }

    /// A recusa (em português) de **construir** (PAREDE, ABERTURA): só vale com o alvo livre e a
    /// planta (ou o desenho livre) na tela. No papel e numa vista, as paredes não se criam.
    pub(super) fn recusa_de_construcao(&self) -> Option<String> {
        if !self.alvo.e_livre() {
            return Some(
                "PAREDE, ABERTURA, PONTO DE INSTALAÇÃO, COMANDA e LIGAR só valem na aba Planta: aqui se desenha e se anota (linhas, \
                 textos, cotas)."
                    .to_owned(),
            );
        }
        self.recusa_de_edicao_fora_da_planta()
    }

    /// A recusa (em português) de desenhar, editar ou construir quando a vista na tela é a
    /// elevação, o corte ou o detalhe: somente leitura. `None` com o desenho livre ou a planta.
    pub(super) fn recusa_de_edicao_fora_da_planta(&self) -> Option<String> {
        // No papel e numa vista o alvo é outro desenho: o seletor não manda (etapa 6C).
        if self.que_mostrar.permite_edicao() || !self.alvo.e_livre() {
            return None;
        }
        Some(format!(
            "A vista «{}» é somente leitura: desenhar, editar e construir (PAREDE, ABERTURA, PONTO DE INSTALAÇÃO, COMANDA e LIGAR) só valem na Planta ou no desenho livre. Escolha uma delas no seletor.",
            self.que_mostrar.rotulo()
        ))
    }

    /// Quantas vezes a vista gerada foi refeita desde que a planta nasceu (para testar que uma mudança
    /// das caixas P99 a refaz e que um quadro sem mudança não a refaz).
    pub fn reconstrucoes_da_vista_gerada(&self) -> u64 {
        self.reconstrucoes_da_vista_gerada
    }

    /// Quantas vezes o cache do desenho livre (a parte cara do quadro) foi refeito desde que a
    /// planta nasceu. Serve para medir e testar que uma mudança do projeto o refaz **uma** vez.
    pub fn reconstrucoes_do_cache(&self) -> u64 {
        self.reconstrucoes_do_cache
    }

    /// O desenho livre na tela está religado às posições atuais do projeto (há cota ligada a objeto
    /// que se refez)? Para saber se a cota acompanhou sem ler o quadro.
    pub fn desenho_livre_esta_religado(&self) -> bool {
        self.cache_livre
            .as_ref()
            .is_some_and(|(_, c)| c.religado.is_some())
    }

    /// O erro da última geração da vista (parede que sumiu, elevação paralela...).
    pub fn erro_da_vista(&self) -> Option<&str> {
        self.erro_da_vista.as_deref()
    }
}

#[cfg(test)]
mod testes {
    use std::collections::BTreeMap;

    use modelo::{
        Ambiente, ApoioDoPonto, Comodo, ConteudoDaPlanta, Eletroduto, Erro, EstadoDoEletroduto,
        Fase, LadoReferencia, Nivel, Parede, PercursoDoEletroduto, Ponto, TipoDePonto,
    };

    use super::*;

    const LARGURA: f64 = 4000.0;
    const PROFUNDIDADE: f64 = 3000.0;

    /// Os sete pontos da sala de teste: LT no forro; LP, S, QD, TB, AF e DD nas quatro paredes.
    struct Pontos {
        lt: Id<Ponto>,
        lp: Id<Ponto>,
        s: Id<Ponto>,
        qd: Id<Ponto>,
        tb: Id<Ponto>,
        dd: Id<Ponto>,
        af: Id<Ponto>,
    }

    struct Sala {
        projeto: Projeto,
        nivel: Id<Nivel>,
        pontos: Pontos,
    }

    fn ponto(tipo: TipoDePonto, apoio: ApoioDoPonto) -> Ponto {
        Ponto {
            tipo,
            apoio,
            altura: Some(1200.0),
            cano: vec![],
            potencia_w: None,
            comandos: vec![],
            circuito: None,
            observacao: String::new(),
            fase: Fase::Construir,
            etiquetas: vec![],
        }
    }

    fn inserir_ponto(projeto: &mut Projeto, ponto: Ponto) -> Id<Ponto> {
        let (id, _) = projeto
            .transacao("ponto", |tx| Ok::<_, Erro>(tx.inserir(ponto)))
            .unwrap();
        id
    }

    /// Uma sala de 4000 x 3000 mm, com as quatro paredes e os sete pontos. Dois eletrodutos
    /// manuais: S com LP, e QD com TB (teto, flecha de 300 mm).
    fn sala() -> Sala {
        let mut projeto = Projeto::novo("Instalações");
        let ((nivel, ambiente, comodo), _) = projeto
            .transacao("obra", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".to_owned(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                });
                let ambiente = tx.inserir(Ambiente {
                    nome: "Sala".to_owned(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                    codigo: 1,
                });
                let comodo = tx.inserir(Comodo {
                    nome: "Sala".to_owned(),
                    nivel,
                    ambiente: Some(ambiente),
                    contorno: vec![
                        PontoPlanta { x: 0.0, y: 0.0 },
                        PontoPlanta { x: LARGURA, y: 0.0 },
                        PontoPlanta {
                            x: LARGURA,
                            y: PROFUNDIDADE,
                        },
                        PontoPlanta {
                            x: 0.0,
                            y: PROFUNDIDADE,
                        },
                    ],
                    pe_direito: None,
                    etiquetas: vec![],
                    medidas_travadas: vec![],
                });
                Ok::<_, Erro>((nivel, ambiente, comodo))
            })
            .unwrap();
        let cantos = [
            (
                PontoPlanta { x: 0.0, y: 0.0 },
                PontoPlanta { x: LARGURA, y: 0.0 },
            ),
            (
                PontoPlanta { x: LARGURA, y: 0.0 },
                PontoPlanta {
                    x: LARGURA,
                    y: PROFUNDIDADE,
                },
            ),
            (
                PontoPlanta {
                    x: LARGURA,
                    y: PROFUNDIDADE,
                },
                PontoPlanta {
                    x: 0.0,
                    y: PROFUNDIDADE,
                },
            ),
            (
                PontoPlanta {
                    x: 0.0,
                    y: PROFUNDIDADE,
                },
                PontoPlanta { x: 0.0, y: 0.0 },
            ),
        ];
        let (paredes, _) = projeto
            .transacao("paredes", |tx| {
                let ids: Vec<Id<Parede>> = cantos
                    .iter()
                    .map(|&(inicio, fim)| {
                        tx.inserir(Parede {
                            ambiente,
                            nivel: Some(nivel),
                            inicio,
                            fim,
                            espessura: 150.0,
                            altura: 2700.0,
                            lado_referencia: LadoReferencia::Centro,
                            fase: Fase::Existente,
                            etiquetas: vec![],
                            material_face_esquerda: None,
                            material_face_direita: None,
                        })
                    })
                    .collect();
                Ok::<_, Erro>(ids)
            })
            .unwrap();
        let na_parede = |i: usize, posicao: f64| ApoioDoPonto::Parede {
            parede: paredes[i],
            posicao,
            lado_referencia: false,
        };
        let lt = inserir_ponto(
            &mut projeto,
            ponto(
                TipoDePonto::LuzDeTeto,
                ApoioDoPonto::Forro {
                    comodo,
                    ponto: PontoPlanta {
                        x: 2000.0,
                        y: 1500.0,
                    },
                },
            ),
        );
        let lp = inserir_ponto(
            &mut projeto,
            ponto(TipoDePonto::LuzDeParede, na_parede(2, 1000.0)),
        );
        let s = inserir_ponto(
            &mut projeto,
            ponto(TipoDePonto::Interruptor, na_parede(1, 1000.0)),
        );
        let qd = inserir_ponto(
            &mut projeto,
            ponto(TipoDePonto::Quadro, na_parede(0, 500.0)),
        );
        let tb = inserir_ponto(
            &mut projeto,
            ponto(TipoDePonto::TomadaBaixa, na_parede(3, 1500.0)),
        );
        let dd = inserir_ponto(
            &mut projeto,
            ponto(TipoDePonto::Dados, na_parede(1, 2000.0)),
        );
        let af = inserir_ponto(
            &mut projeto,
            ponto(TipoDePonto::AguaFria, na_parede(0, 3500.0)),
        );
        projeto
            .transacao("eletrodutos", |tx| {
                tx.inserir(Eletroduto {
                    a: s,
                    b: lp,
                    percurso: PercursoDoEletroduto::Teto,
                    flecha: 300.0,
                    estado: EstadoDoEletroduto::Manual,
                });
                tx.inserir(Eletroduto {
                    a: qd,
                    b: tb,
                    percurso: PercursoDoEletroduto::Teto,
                    flecha: 300.0,
                    estado: EstadoDoEletroduto::Manual,
                });
                Ok::<_, Erro>(())
            })
            .unwrap();
        Sala {
            projeto,
            nivel,
            pontos: Pontos {
                lt,
                lp,
                s,
                qd,
                tb,
                dd,
                af,
            },
        }
    }

    /// Liga a opção "Dados e TV em folha própria" do projeto.
    fn com_dados_em_folha(projeto: &mut Projeto) {
        projeto
            .transacao("opção", |tx| {
                tx.alterar_meta(|m| m.dados_e_tv_em_folha_propria = true);
                Ok::<_, Erro>(())
            })
            .unwrap();
    }

    fn vista(
        projeto: &Projeto,
        escopo: Escopo,
        instalacoes: Option<ConteudoDaPlanta>,
    ) -> VistaGeradaPronta {
        let caixas = BTreeMap::new();
        gerar(projeto, QueMostrar::Planta(escopo), &caixas, instalacoes).unwrap()
    }

    /// Quantas entidades da camada de eletroduto a planta com `instalacoes` desenha.
    fn eletrodutos_na_planta(
        projeto: &Projeto,
        escopo: Escopo,
        instalacoes: Option<ConteudoDaPlanta>,
    ) -> usize {
        let parametros = ParametrosVista {
            instalacoes,
            ..ParametrosVista::default()
        };
        let caixas = BTreeMap::new();
        gerar_planta_com_caixas_p99(projeto, escopo, &parametros, &caixas)
            .documento
            .modelo
            .iter()
            .filter(|e| e.comuns.camada == camadas::ELETRODUTO)
            .count()
    }

    /// Quais dos sete pontos a vista mostra, na ordem LT, LP, S, QD, TB, DD, AF.
    fn quais(v: &VistaGeradaPronta, p: &Pontos) -> [bool; 7] {
        [p.lt, p.lp, p.s, p.qd, p.tb, p.dd, p.af]
            .map(|id| v.objetos.entidades.contains_key(&id.uuid()))
    }

    #[test]
    fn so_simbolos_e_a_planta_de_antes() {
        let s = sala();
        let escopo = Escopo::Nivel(Some(s.nivel));
        let nova = vista(&s.projeto, escopo, None);
        let caixas = BTreeMap::new();
        let antiga =
            gerar_planta_com_caixas_p99(&s.projeto, escopo, &ParametrosVista::default(), &caixas);
        let montada = Exibicao::montar(&antiga.documento, &OpcoesExibicao::default());
        assert!(!montada.primitivas.is_empty());
        assert_eq!(
            format!("{:?}", nova.exibicao.primitivas),
            format!("{:?}", montada.primitivas)
        );
        assert_eq!(
            format!("{:?}", nova.origens),
            format!("{:?}", antiga.origens)
        );
    }

    #[test]
    fn cada_opcao_mostra_so_os_pontos_dela() {
        let s = sala();
        let escopo = Escopo::Nivel(Some(s.nivel));
        let p = &s.pontos;
        // Ordem: LT, LP, S, QD, TB, DD, AF.
        assert_eq!(
            quais(&vista(&s.projeto, escopo, Some(ConteudoDaPlanta::Luz)), p),
            [true, true, true, true, false, false, false]
        );
        assert_eq!(
            quais(&vista(&s.projeto, escopo, Some(ConteudoDaPlanta::Forca)), p),
            [false, false, false, true, true, true, false]
        );
        assert_eq!(
            quais(
                &vista(&s.projeto, escopo, Some(ConteudoDaPlanta::Hidraulica)),
                p
            ),
            [false, false, false, false, false, false, true]
        );
        assert_eq!(
            quais(&vista(&s.projeto, escopo, None), p),
            [true, true, true, true, true, true, true]
        );
        assert_eq!(
            eletrodutos_na_planta(&s.projeto, escopo, Some(ConteudoDaPlanta::Luz)),
            1
        );
        assert_eq!(
            eletrodutos_na_planta(&s.projeto, escopo, Some(ConteudoDaPlanta::Forca)),
            1
        );
        assert_eq!(eletrodutos_na_planta(&s.projeto, escopo, None), 0);
        assert_eq!(
            eletrodutos_na_planta(&s.projeto, escopo, Some(ConteudoDaPlanta::Hidraulica)),
            0
        );

        let mut com_folha = sala();
        com_dados_em_folha(&mut com_folha.projeto);
        let escopo_folha = Escopo::Nivel(Some(com_folha.nivel));
        let pf = &com_folha.pontos;
        assert_eq!(
            quais(
                &vista(
                    &com_folha.projeto,
                    escopo_folha,
                    Some(ConteudoDaPlanta::Forca)
                ),
                pf
            ),
            [false, false, false, true, true, false, false]
        );

        let mut com_dados = sala();
        com_dados_em_folha(&mut com_dados.projeto);
        let escopo_dados = Escopo::Nivel(Some(com_dados.nivel));
        let pd = &com_dados.pontos;
        assert_eq!(
            quais(
                &vista(
                    &com_dados.projeto,
                    escopo_dados,
                    Some(ConteudoDaPlanta::DadosETv)
                ),
                pd
            ),
            [false, false, false, true, false, true, false]
        );
    }
}
