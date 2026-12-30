//! O **alvo da edição** da [`Planta`]: onde caem os comandos de desenho e edição (etapa 6C).
//!
//! A aba Planta edita o **desenho livre** do projeto ([`AlvoDaEdicao::Livre`]). A aba Prancha
//! reaproveita a mesma lógica (linha de comando, captura, seleção, alças, máquinas) trocando só o
//! alvo, para os comandos da etapa 5 valerem:
//!
//! | Alvo | Onde caem os objetos | Coordenadas | Contexto dos comandos |
//! |---|---|---|---|
//! | [`Livre`](AlvoDaEdicao::Livre) | desenho livre do projeto | mm do modelo | espaço do modelo |
//! | [`Papel`](AlvoDaEdicao::Papel) | a folha do desenho da prancha | mm **de papel** | `na_folha(n)` |
//! | [`Vista`](AlvoDaEdicao::Vista) | o desenho livre da vista (criado no primeiro comando) | mm do modelo, **da vista** | `na_escala_da_vista(n)` |
//!
//! # Papel
//!
//! O que se vê e se seleciona é só o que o usuário desenhou no papel (linhas, textos, cotas de
//! papel): as janelas de vista **não** entram na seleção da planta (a sessão da prancha as
//! trata: mover, redimensionar, travar). A captura de pontos acha as pontas e meios dessas
//! entidades.
//!
//! # Vista
//!
//! O desenho livre da vista é lido religado ao modelo atual: as cotas ligadas a objetos vão para
//! onde os objetos estão **agora** (`religar_cotas`), e a **primeira edição** depois de o modelo
//! mudar grava essa religação no mesmo passo de desfazer do comando (pendência do 6A: o que está
//! gravado não fica para trás do que se vê). O gerado da vista (paredes, móveis, cotas
//! automáticas) é só leitura e **captura** pontos: cota-se e anota-se por cima dele. A altura
//! padrão do texto vale 2,5 mm **de papel** (2,5 x denominador em mm do modelo) e a escala padrão da
//! hachura acompanha o denominador (O5 da revisão do 6A). PAREDE e ABERTURA não valem fora da
//! planta.

use std::sync::Arc;

use cad2d::captura::FonteDeCaptura;
use cad2d::exibicao::{
    ConteudoDaVista, Exibicao, OpcoesExibicao, VistasDasJanelas, mm_por_unidade,
};
use cad2d::indice::IndiceEntidades;
use cad2d::prancha::gerar_documentos_da_vista;
use cad2d::vistas::{LimitesDaVista, papel_para_modelo};
use modelo::{DefinicaoDeVista, Desenho2D, Forma2D, Id, Projeto};

use super::Planta;
use super::vista::{DesenhoEmCache, VistaGeradaPronta, montar_livre};

/// A altura padrão do texto, em mm **de papel** (a do `Standard`).
pub const ALTURA_DO_TEXTO_EM_MM_DE_PAPEL: f64 = 2.5;

/// Onde os comandos da [`Planta`] caem. Ver o módulo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlvoDaEdicao {
    /// O desenho livre do projeto (a aba Planta).
    Livre,
    /// A folha `folha` (índice) do desenho `desenho` de uma prancha, em mm de papel.
    Papel {
        desenho: Id<Desenho2D>,
        folha: usize,
    },
    /// O desenho livre de uma vista, na escala `1:denominador` dela.
    Vista {
        vista: Id<DefinicaoDeVista>,
        denominador: u32,
    },
}

impl AlvoDaEdicao {
    /// O denominador da escala quando o alvo é uma vista.
    pub fn denominador(&self) -> Option<u32> {
        match self {
            AlvoDaEdicao::Vista { denominador, .. } => Some(*denominador),
            _ => None,
        }
    }

    pub fn e_livre(&self) -> bool {
        matches!(self, AlvoDaEdicao::Livre)
    }
}

impl Planta {
    /// O alvo da edição de agora.
    pub fn alvo(&self) -> AlvoDaEdicao {
        self.alvo
    }

    /// Troca o alvo. Cancela o comando em andamento, limpa a seleção e joga fora os caches. Numa
    /// vista, a altura padrão do texto passa a 2,5 mm de papel (2,5 x denominador no modelo); ao
    /// sair dela, volta a 2,5.
    pub fn definir_alvo(&mut self, alvo: AlvoDaEdicao) {
        if self.alvo == alvo {
            return;
        }
        self.largar_edicao();
        self.alvo = alvo;
        self.memoria.altura_do_texto = match alvo.denominador() {
            Some(d) => papel_para_modelo(d, ALTURA_DO_TEXTO_EM_MM_DE_PAPEL),
            None => ALTURA_DO_TEXTO_EM_MM_DE_PAPEL,
        };
        self.invalidar();
        self.linha.pedir("Comando:");
    }

    /// Larga a edição em andamento: o comando, a seleção, o gesto e a dinâmica. É o que fica para trás quando o
    /// alvo ou o desenho que se edita muda.
    pub(super) fn largar_edicao(&mut self) {
        self.maquina = None;
        self.pendente.limpar();
        self.selecao.limpar();
        self.gesto = super::Gesto::Nenhum;
        self.marcador = None;
        self.destaque = None;
        self.dinamica.limpar();
    }

    /// A caixa que `ZOOM E` enquadra no lugar do conteúdo (a folha inteira, na prancha). `None`:
    /// o conteúdo do desenho.
    pub fn definir_area_de_enquadramento(
        &mut self,
        area: Option<(modelo::Ponto2D, modelo::Ponto2D)>,
    ) {
        self.area_de_enquadramento = area;
    }

    /// A entidade de cima sob a mira em `p` (pontos do alvo), para quem precisa saber se um
    /// clique cai num objeto antes de decidir quem o trata (a sessão da prancha, que também trata
    /// as janelas).
    pub fn entidade_sob_o_ponto(
        &mut self,
        mundo: &super::Mundo<'_>,
        p: modelo::Ponto2D,
    ) -> Option<Id<modelo::Entidade2D>> {
        self.entidade_em(mundo, p)
    }

    /// Limpa a seleção de objetos.
    pub fn limpar_selecao(&mut self) {
        self.selecao.limpar();
    }

    /// O denominador da vista que é o alvo (1 fora de vista): o `escala_da_vista` das máquinas.
    pub(super) fn denominador_do_alvo(&self) -> u32 {
        self.alvo.denominador().unwrap_or(1).max(1)
    }
}

/// O desenho livre em cache para o alvo.
pub(super) fn montar_do_alvo(
    projeto: &Projeto,
    alvo: AlvoDaEdicao,
    desenho: Option<Id<Desenho2D>>,
) -> DesenhoEmCache {
    match alvo {
        AlvoDaEdicao::Papel { desenho, folha } => montar_papel(projeto, desenho, folha),
        _ => montar_livre(projeto, desenho),
    }
}

/// O cache do papel: as entidades da folha **menos as janelas** (a sessão da prancha cuida delas).
fn montar_papel(projeto: &Projeto, desenho: Id<Desenho2D>, folha: usize) -> DesenhoEmCache {
    let Some(d) = projeto.desenhos().obter(desenho) else {
        return montar_livre(projeto, None);
    };
    let doc = &d.documento;
    let Some(f) = doc.folhas.get(folha) else {
        return montar_livre(projeto, None);
    };
    let janelas: Vec<_> = f
        .entidades
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Janela(_)))
        .map(|e| e.id)
        .collect();
    // As janelas de vista entram como "adiadas" (só a borda): o desenho do modelo nelas não é do
    // papel. Depois as primitivas das janelas saem.
    let mut mapa: VistasDasJanelas<'_> = std::collections::HashMap::new();
    for e in &f.entidades {
        if let Forma2D::Janela(j) = &e.forma
            && let Some(v) = j.vista
        {
            mapa.insert(v, ConteudoDaVista::Adiada);
        }
    }
    let opcoes = OpcoesExibicao::default();
    let mut exibicao = Exibicao::montar_folha_com_vistas(doc, f, &mapa, &opcoes);
    exibicao
        .primitivas
        .retain(|p| p.origem.is_none_or(|o| !janelas.contains(&o)));
    DesenhoEmCache {
        exibicao: Arc::new(exibicao),
        fonte: Arc::new(
            FonteDeCaptura::da_folha(doc, folha)
                .unwrap_or_else(|| FonteDeCaptura::do_modelo(&modelo::Documento2D::novo())),
        ),
        indice: Arc::new(IndiceEntidades::novo(doc)),
        mm_por_unidade: mm_por_unidade(doc.unidade),
        religado: None,
    }
}

/// A vista gerada do alvo `Vista` (para capturar pontos e mostrar de fundo).
pub(super) fn gerada_da_vista(
    projeto: &Projeto,
    vista: Id<DefinicaoDeVista>,
) -> Result<VistaGeradaPronta, String> {
    let docs = gerar_documentos_da_vista(projeto, vista, LimitesDaVista::default());
    if docs.gerada.modelo.is_empty() && projeto.obter(vista).is_none() {
        return Err("A vista não existe mais.".to_owned());
    }
    let exibicao = Exibicao::montar(&docs.gerada, &OpcoesExibicao::default());
    let fonte = FonteDeCaptura::do_modelo(&docs.gerada);
    // As origens só valem para a planta (e a planta de caderno): as outras vistas não as têm.
    let planta = projeto.obter(vista).is_some_and(|d| {
        matches!(
            d.tipo,
            modelo::TipoDaVista::Planta { .. } | modelo::TipoDaVista::PlantaDoCaderno { .. }
        )
    });
    let origens = if planta {
        docs.origens
    } else {
        Default::default()
    };
    Ok(VistaGeradaPronta {
        exibicao: Arc::new(exibicao),
        fonte: Arc::new(fonte),
        avisos: Vec::new(),
        objetos: Default::default(),
        origens: Arc::new(origens),
    })
}
