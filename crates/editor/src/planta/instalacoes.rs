//! O que a aba Planta mostra dos pontos de instalação (E5a): só símbolos, luz, força, dados e TV ou
//! hidráulica. A escolha é estado da tela: não é gravada no projeto.
//!
//! "Dados e TV" só é oferecida quando o projeto liga `Meta::dados_e_tv_em_folha_propria`; com a
//! opção desligada, uma escolha antiga de dados e TV vale como força ([`InstalacoesNaPlanta::em_vigor`]).

use modelo::{ConteudoDaPlanta, FamiliaDoPonto, Projeto};

use super::{Mundo, Planta};
use crate::selecao::{Item, Selecao};

/// O que a aba Planta mostra dos pontos de instalação. Não é gravado: é estado da tela.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InstalacoesNaPlanta {
    #[default]
    SoSimbolos,
    Luz,
    Forca,
    DadosETv,
    Hidraulica,
}

impl InstalacoesNaPlanta {
    /// O nome da opção como o seletor o mostra.
    pub fn rotulo(self) -> &'static str {
        match self {
            Self::SoSimbolos => "Só símbolos",
            Self::Luz => "Luz",
            Self::Forca => "Força",
            Self::DadosETv => "Dados e TV",
            Self::Hidraulica => "Hidráulica",
        }
    }

    /// O conteúdo da planta desta opção; `None` quando a planta é só símbolos.
    pub fn conteudo(self) -> Option<ConteudoDaPlanta> {
        match self {
            Self::SoSimbolos => None,
            Self::Luz => Some(ConteudoDaPlanta::Luz),
            Self::Forca => Some(ConteudoDaPlanta::Forca),
            Self::DadosETv => Some(ConteudoDaPlanta::DadosETv),
            Self::Hidraulica => Some(ConteudoDaPlanta::Hidraulica),
        }
    }

    /// A família de pontos que a opção mostra; `None` em "Só símbolos".
    pub fn familia(self) -> Option<FamiliaDoPonto> {
        match self {
            Self::SoSimbolos => None,
            Self::Luz => Some(FamiliaDoPonto::Luz),
            Self::Forca => Some(FamiliaDoPonto::Forca),
            Self::DadosETv => Some(FamiliaDoPonto::Dados),
            Self::Hidraulica => Some(FamiliaDoPonto::Hidraulica),
        }
    }

    /// As opções que o seletor oferece para este projeto, nesta ordem.
    pub fn opcoes(projeto: &Projeto) -> Vec<Self> {
        let mut opcoes = vec![Self::SoSimbolos, Self::Luz, Self::Forca];
        if projeto.meta().dados_e_tv_em_folha_propria {
            opcoes.push(Self::DadosETv);
        }
        opcoes.push(Self::Hidraulica);
        opcoes
    }

    /// A opção que vale de fato: "Dados e TV" com a folha própria desligada vira força.
    pub fn em_vigor(self, projeto: &Projeto) -> Self {
        match self {
            Self::DadosETv if !projeto.meta().dados_e_tv_em_folha_propria => Self::Forca,
            outra => outra,
        }
    }
}

impl Planta {
    /// A opção que a planta mostra agora, já com [`InstalacoesNaPlanta::em_vigor`].
    pub fn instalacoes(&self, projeto: &Projeto) -> InstalacoesNaPlanta {
        self.instalacoes.em_vigor(projeto)
    }

    /// A família e o nível dos eletrodutos que a planta mostra agora, para a tela sugerir e ligar.
    /// `None` fora da planta gerada, em "Só símbolos" e em "Hidráulica" (não tem eletroduto).
    pub fn nivel_e_familia_dos_eletrodutos(
        &self,
        projeto: &modelo::Projeto,
    ) -> Option<(Option<modelo::Id<modelo::Nivel>>, modelo::FamiliaDoPonto)> {
        if !self.e_planta_gerada() {
            return None;
        }
        let familia = match self.instalacoes(projeto) {
            InstalacoesNaPlanta::Luz => modelo::FamiliaDoPonto::Luz,
            InstalacoesNaPlanta::Forca => modelo::FamiliaDoPonto::Forca,
            InstalacoesNaPlanta::DadosETv => modelo::FamiliaDoPonto::Dados,
            InstalacoesNaPlanta::SoSimbolos | InstalacoesNaPlanta::Hidraulica => return None,
        };
        // Sem nível no escopo (ou ambiente sem nível), vale o nível mais baixo, como `nivel_do_ponto`.
        let mais_baixo = || projeto.vista().nivel_mais_baixo();
        let nivel = match self.escopo_da_tela()? {
            cad2d::vistas::Escopo::Nivel(Some(n)) => Some(n),
            cad2d::vistas::Escopo::Nivel(None) => mais_baixo(),
            cad2d::vistas::Escopo::Ambiente(a) => {
                projeto.ambientes().obter(a)?.nivel.or_else(mais_baixo)
            }
            // O prédio inteiro não tem um nível para sugerir.
            cad2d::vistas::Escopo::Predio => return None,
        };
        Some((nivel, familia))
    }

    /// Troca o que a planta mostra dos pontos. Guarda a escolha; a tela segue a opção em vigor
    /// ([`InstalacoesNaPlanta::em_vigor`]). Se a opção em vigor não muda, a tela não muda: não tira nada
    /// da seleção. Não enquadra nem cria passo de desfazer.
    pub fn mostrar_instalacoes(&mut self, mundo: &mut Mundo<'_>, i: InstalacoesNaPlanta) {
        let antes = self.instalacoes(&*mundo.projeto);
        self.instalacoes = i;
        let depois = self.instalacoes(&*mundo.projeto);
        self.conferir_primeiro_do_ligar(&*mundo.projeto);
        if antes == depois {
            return;
        }
        let Some(selecao) = mundo.selecao_do_modelo.as_deref_mut() else {
            return;
        };
        tirar_pontos_que_a_opcao_nao_mostra(selecao, &*mundo.projeto, depois.conteudo());
    }
}

/// Tira da seleção do modelo os pontos que o conteúdo `conteudo` não mostra. É a regra de
/// [`Planta::mostrar_instalacoes`] e de `Sessao::sincronizar_planta`; os outros itens ficam.
pub(crate) fn tirar_pontos_que_a_opcao_nao_mostra(
    selecao: &mut Selecao,
    projeto: &Projeto,
    conteudo: Option<ConteudoDaPlanta>,
) {
    let dados_em_folha = projeto.meta().dados_e_tv_em_folha_propria;
    selecao.manter_so(|item| match item {
        Item::Ponto(id) => projeto
            .pontos()
            .obter(id)
            .is_none_or(|p| conteudo.is_none_or(|c| c.mostra_ponto(p.tipo, dados_em_folha))),
        Item::Eletroduto(id) => eletroduto_mostrado(projeto, id, conteudo, dados_em_folha),
        _ => true,
    });
}

/// O eletroduto fica na seleção se existe, não está recusado e a opção mostra os dois pontos dele.
/// Em "Só símbolos" (sem conteúdo) nenhum fica.
fn eletroduto_mostrado(
    projeto: &Projeto,
    id: modelo::Id<modelo::Eletroduto>,
    conteudo: Option<ConteudoDaPlanta>,
    dados_em_folha: bool,
) -> bool {
    let (Some(e), Some(c)) = (projeto.eletrodutos().obter(id), conteudo) else {
        return false;
    };
    if e.estado == modelo::EstadoDoEletroduto::Recusado {
        return false;
    }
    let mostra = |p: modelo::Id<modelo::Ponto>| {
        projeto
            .pontos()
            .obter(p)
            .is_some_and(|ponto| c.mostra_ponto(ponto.tipo, dados_em_folha))
    };
    mostra(e.a) && mostra(e.b)
}
