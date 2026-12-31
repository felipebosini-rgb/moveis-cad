//! As tabelas do projeto vistas de forma genérica: nome de tabela, referência a qualquer
//! objeto, o traço [`Objeto`] e a [`Alteracao`] de um objeto num registro.

use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ambiente::{Abertura, Ambiente, Parede};
use crate::apresentacao::{Cena, Desenho2D, Etiqueta};
use crate::aviso::AvisoAceito;
use crate::catalogo::{ItemFerragem, Material};
use crate::chapa::Chapa;
use crate::construcao::{Cobertura, Comodo, Escada, Forro, Laje, Nivel, Pilar, Piso, Ponto, Viga};
use crate::diferenca::{AlteracaoDesenho, AlteracaoModeloLivre};
use crate::eletroduto::Eletroduto;
use crate::erro::Erro;
use crate::id::Id;
use crate::livre::ObjetoLivre;
use crate::malha::{ObjetoMalha, Recurso};
use crate::movel::{FerragemAplicada, Movel};
use crate::ponte::{AprovacaoDaPonte, ItemDaPonte, JustificativaDaPonte, Remessa};
use crate::prancha::Prancha;
use crate::projeto::{Dados, Meta};
use crate::registro::Entrada;
use crate::tabela::Tabela;
use crate::transacao::Tx;
use crate::vista::DefinicaoDeVista;

/// Referência a um objeto de qualquer tabela (para mensagens de erro e registros).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct IdQualquer {
    pub tabela: NomeTabela,
    pub id: Uuid,
}

impl IdQualquer {
    /// Referência tipada a partir de um [`Id`].
    pub fn de<T: Objeto>(id: Id<T>) -> Self {
        IdQualquer {
            tabela: T::TABELA,
            id: id.uuid(),
        }
    }

    /// Os dados gerais do projeto ([`Meta`]), que não têm identificador próprio.
    pub const fn meta() -> Self {
        IdQualquer {
            tabela: NomeTabela::Meta,
            id: Uuid::nil(),
        }
    }
}

impl fmt::Display for IdQualquer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.tabela == NomeTabela::Meta {
            f.write_str(self.tabela.singular())
        } else {
            write!(f, "{} {}", self.tabela.singular(), self.id)
        }
    }
}

pub(crate) mod selado {
    /// Impede que outros pacotes implementem [`Objeto`](super::Objeto).
    pub trait Selado {}
}

/// Tipo que mora numa tabela do projeto. Implementado só pelos tipos do modelo; serve para
/// as operações genéricas de [`Tx`] e [`Projeto`](crate::Projeto).
pub trait Objeto: Clone + PartialEq + fmt::Debug + selado::Selado + Sized {
    /// Tabela onde o tipo mora.
    const TABELA: NomeTabela;
    #[doc(hidden)]
    fn tabela(d: &Dados) -> &Tabela<Self>;
    #[doc(hidden)]
    fn tabela_mut(d: &mut Dados) -> &mut Tabela<Self>;
    #[doc(hidden)]
    fn embrulhar(e: Entrada<Self>) -> Alteracao;
}

macro_rules! tabelas {
    ($( $variante:ident, $campo:ident, $tipo:ty, $singular:literal; )*) => {
        /// Nome de uma tabela do projeto (e dos dados gerais, `meta`). No JSON, o nome do
        /// campo da tabela em `projeto.json` (`"chapas"`, `"itens_ferragem"`...).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum NomeTabela {
            Meta,
            $( $variante, )*
        }

        impl NomeTabela {
            /// Nome de um objeto da tabela, no singular, para mensagens.
            pub const fn singular(self) -> &'static str {
                match self {
                    NomeTabela::Meta => "dados do projeto",
                    $( NomeTabela::$variante => $singular, )*
                }
            }
        }

        /// Alteração de um objeto num [`Registro`](crate::Registro): o estado antes e depois.
        ///
        /// No JSON: `{"tabela": "chapas", "id": "<uuid>", "antes": {...} | null,
        /// "depois": {...} | null}`; para os dados gerais,
        /// `{"tabela": "meta", "antes": {...}, "depois": {...}}`.
        ///
        /// **Desenho 2D.** Um desenho que continua existindo é alterado por
        /// [`Alteracao::DiferencaDesenho`] (só o que mudou: ver [`AlteracaoDesenho`]), não pelo
        /// desenho inteiro antes e depois. A entrada `desenhos` com `antes` e `depois` dos dois
        /// lados é a forma antiga (diário e arquivos já gravados): continua sendo lida e
        /// aplicada, mas nenhuma transação nova a produz. Inserir e remover um desenho usam a
        /// entrada `desenhos` com um lado só.
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(tag = "tabela", rename_all = "snake_case")]
        pub enum Alteracao {
            Meta {
                antes: Box<Meta>,
                depois: Box<Meta>,
            },
            /// O que mudou num desenho 2D que continua existindo.
            DiferencaDesenho(Box<AlteracaoDesenho>),
            /// O que mudou num modelo livre que continua existindo (ver [`AlteracaoModeloLivre`]).
            /// Inserir e remover um modelo livre usam a entrada `modelos_livres` com um lado só.
            DiferencaModeloLivre(Box<AlteracaoModeloLivre>),
            $( $variante(Box<Entrada<$tipo>>), )*
        }

        $(
            impl selado::Selado for $tipo {}

            impl Objeto for $tipo {
                const TABELA: NomeTabela = NomeTabela::$variante;
                fn tabela(d: &Dados) -> &Tabela<Self> {
                    &d.$campo
                }
                fn tabela_mut(d: &mut Dados) -> &mut Tabela<Self> {
                    &mut d.$campo
                }
                fn embrulhar(e: Entrada<Self>) -> Alteracao {
                    Alteracao::$variante(Box::new(e))
                }
            }
        )*

        impl Alteracao {
            /// O objeto alterado.
            pub fn objeto(&self) -> IdQualquer {
                match self {
                    Alteracao::Meta { .. } => IdQualquer::meta(),
                    Alteracao::DiferencaDesenho(a) => IdQualquer::de(a.id),
                    Alteracao::DiferencaModeloLivre(a) => IdQualquer::de(a.id),
                    $( Alteracao::$variante(e) => e.objeto(), )*
                }
            }

            /// A mesma alteração ao contrário (antes e depois trocados).
            pub fn inverso(&self) -> Alteracao {
                match self {
                    Alteracao::Meta { antes, depois } => Alteracao::Meta {
                        antes: depois.clone(),
                        depois: antes.clone(),
                    },
                    Alteracao::DiferencaDesenho(a) => {
                        Alteracao::DiferencaDesenho(Box::new(a.inverso()))
                    }
                    Alteracao::DiferencaModeloLivre(a) => {
                        Alteracao::DiferencaModeloLivre(Box::new(a.inverso()))
                    }
                    $( Alteracao::$variante(e) => Alteracao::$variante(Box::new(e.inverso())), )*
                }
            }

            /// Se antes e depois são iguais (a alteração não muda nada).
            pub fn e_nula(&self) -> bool {
                match self {
                    Alteracao::Meta { antes, depois } => antes == depois,
                    Alteracao::DiferencaDesenho(a) => a.e_nula(),
                    Alteracao::DiferencaModeloLivre(a) => a.e_nula(),
                    $( Alteracao::$variante(e) => e.antes == e.depois, )*
                }
            }

            /// A alteração que junta esta com `seguinte`, aplicada logo depois (para cada
            /// objeto, o "antes" mais antigo e o "depois" mais novo). `None` se `seguinte` não
            /// continua esta: não é o mesmo objeto, ou o "antes" dela não é o "depois" desta.
            ///
            /// Duas diferenças de desenho se compõem sem o desenho inteiro; uma diferença
            /// seguida (ou precedida) da forma antiga, com o desenho inteiro, vira a forma
            /// antiga (custa uma cópia do desenho).
            pub(crate) fn fundir_com(&self, seguinte: &Alteracao) -> Option<Alteracao> {
                match (self, seguinte) {
                    (Alteracao::Meta { antes, depois }, Alteracao::Meta { antes: a2, depois: d2 }) => {
                        (depois == a2).then(|| Alteracao::Meta {
                            antes: antes.clone(),
                            depois: d2.clone(),
                        })
                    }
                    (Alteracao::DiferencaDesenho(a), Alteracao::DiferencaDesenho(b)) => a
                        .compor(b)
                        .map(|c| Alteracao::DiferencaDesenho(Box::new(c))),
                    (Alteracao::Desenhos(e), Alteracao::DiferencaDesenho(b)) => b
                        .depois_da_entrada(e)
                        .map(|c| Alteracao::Desenhos(Box::new(c))),
                    (Alteracao::DiferencaDesenho(a), Alteracao::Desenhos(s)) => a
                        .antes_da_entrada(s)
                        .map(|c| Alteracao::Desenhos(Box::new(c))),
                    (Alteracao::DiferencaModeloLivre(a), Alteracao::DiferencaModeloLivre(b)) => a
                        .compor(b)
                        .map(|c| Alteracao::DiferencaModeloLivre(Box::new(c))),
                    (Alteracao::ModelosLivres(e), Alteracao::DiferencaModeloLivre(b)) => b
                        .depois_da_entrada(e)
                        .map(|c| Alteracao::ModelosLivres(Box::new(c))),
                    (Alteracao::DiferencaModeloLivre(a), Alteracao::ModelosLivres(s)) => a
                        .antes_da_entrada(s)
                        .map(|c| Alteracao::ModelosLivres(Box::new(c))),
                    $(
                        (Alteracao::$variante(e), Alteracao::$variante(s)) => {
                            (e.id == s.id && e.depois == s.antes).then(|| {
                                Alteracao::$variante(Box::new(Entrada {
                                    id: e.id,
                                    antes: e.antes.clone(),
                                    depois: s.depois.clone(),
                                }))
                            })
                        }
                    )*
                    _ => None,
                }
            }

            /// Volta o objeto ao "antes" nos dados.
            pub(crate) fn restaurar_antes(&self, d: &mut Dados) {
                match self {
                    Alteracao::Meta { antes, .. } => d.meta = (**antes).clone(),
                    Alteracao::DiferencaDesenho(a) => {
                        if let Some(desenho) = d.desenhos.obter_mut(a.id) {
                            a.aplicar(desenho, false);
                        }
                    }
                    Alteracao::DiferencaModeloLivre(a) => {
                        if let Some(objeto) = d.modelos_livres.obter_mut(a.id) {
                            a.aplicar(objeto, false);
                        }
                    }
                    $( Alteracao::$variante(e) => e.restaurar_antes(d), )*
                }
            }

            /// Copia o estado atual do objeto para o "depois".
            pub(crate) fn preencher_depois(&mut self, d: &Dados) {
                match self {
                    Alteracao::Meta { depois, .. } => *depois = Box::new(d.meta.clone()),
                    // A diferença já nasce completa (ver `Tx`).
                    Alteracao::DiferencaDesenho(_) | Alteracao::DiferencaModeloLivre(_) => {}
                    $( Alteracao::$variante(e) => e.preencher_depois(d), )*
                }
            }

            /// Aplica dentro de uma transação, conferindo que o estado atual é o "antes".
            pub(crate) fn aplicar(&self, tx: &mut Tx<'_>) -> Result<(), Erro> {
                match self {
                    Alteracao::Meta { antes, depois } => {
                        if tx.projeto().meta() != &**antes {
                            return Err(Erro::RegistroNaoConfere {
                                objeto: IdQualquer::meta(),
                            });
                        }
                        let depois = (**depois).clone();
                        tx.alterar_meta(|m| *m = depois);
                        Ok(())
                    }
                    Alteracao::DiferencaDesenho(a) => tx.aplicar_diferenca_desenho(a),
                    Alteracao::DiferencaModeloLivre(a) => tx.aplicar_diferenca_modelo_livre(a),
                    $( Alteracao::$variante(e) => e.aplicar(tx), )*
                }
            }
        }

        impl Dados {
            /// Se o objeto existe.
            pub(crate) fn existe(&self, r: IdQualquer) -> bool {
                match r.tabela {
                    NomeTabela::Meta => true,
                    $( NomeTabela::$variante => self.$campo.contem(Id::<$tipo>::de_uuid(r.id)), )*
                }
            }
        }
    };
}

tabelas! {
    Niveis, niveis, Nivel, "nível";
    Ambientes, ambientes, Ambiente, "ambiente";
    Paredes, paredes, Parede, "parede";
    Aberturas, aberturas, Abertura, "abertura";
    Comodos, comodos, Comodo, "cômodo";
    Pisos, pisos, Piso, "piso";
    Forros, forros, Forro, "forro";
    Pilares, pilares, Pilar, "pilar";
    Vigas, vigas, Viga, "viga";
    Lajes, lajes, Laje, "laje";
    Coberturas, coberturas, Cobertura, "cobertura";
    Escadas, escadas, Escada, "escada";
    Pontos, pontos, Ponto, "ponto";
    Moveis, moveis, Movel, "móvel";
    Chapas, chapas, Chapa, "chapa";
    Ferragens, ferragens, FerragemAplicada, "ferragem";
    Malhas, malhas, ObjetoMalha, "objeto de malha";
    Materiais, materiais, Material, "material";
    ItensFerragem, itens_ferragem, ItemFerragem, "item de ferragem";
    Desenhos, desenhos, Desenho2D, "desenho 2D";
    Cenas, cenas, Cena, "cena";
    Etiquetas, etiquetas, Etiqueta, "etiqueta";
    Recursos, recursos, Recurso, "recurso";
    AvisosAceitos, avisos_aceitos, AvisoAceito, "aviso aceito";
    Vistas, vistas, DefinicaoDeVista, "vista";
    Pranchas, pranchas, Prancha, "prancha";
    ModelosLivres, modelos_livres, ObjetoLivre, "modelo livre";
    Eletrodutos, eletrodutos, Eletroduto, "eletroduto";
    Remessas, remessas, Remessa, "remessa do arquiteto";
    ItensDaPonte, itens_da_ponte, ItemDaPonte, "item da conferência";
    JustificativasDaPonte, justificativas_da_ponte, JustificativaDaPonte, "justificativa da conferência";
    AprovacoesDaPonte, aprovacoes_da_ponte, AprovacaoDaPonte, "aprovação do arquiteto";
}
