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
use crate::construcao::{Comodo, Forro, Nivel, Piso};
use crate::erro::Erro;
use crate::id::Id;
use crate::malha::{ObjetoMalha, Recurso};
use crate::movel::{FerragemAplicada, Movel};
use crate::projeto::{Dados, Meta};
use crate::registro::Entrada;
use crate::tabela::Tabela;
use crate::transacao::Tx;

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
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(tag = "tabela", rename_all = "snake_case")]
        pub enum Alteracao {
            Meta { antes: Meta, depois: Meta },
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
                    $( Alteracao::$variante(e) => Alteracao::$variante(Box::new(e.inverso())), )*
                }
            }

            /// Se antes e depois são iguais (a alteração não muda nada).
            pub fn e_nula(&self) -> bool {
                match self {
                    Alteracao::Meta { antes, depois } => antes == depois,
                    $( Alteracao::$variante(e) => e.antes == e.depois, )*
                }
            }

            /// Se `seguinte` continua esta: o mesmo objeto, e o "antes" dela é o "depois"
            /// desta.
            pub(crate) fn continua_em(&self, seguinte: &Alteracao) -> bool {
                match (self, seguinte) {
                    (Alteracao::Meta { depois, .. }, Alteracao::Meta { antes, .. }) => {
                        depois == antes
                    }
                    $(
                        (Alteracao::$variante(e), Alteracao::$variante(s)) => {
                            e.id == s.id && e.depois == s.antes
                        }
                    )*
                    _ => false,
                }
            }

            /// Junta a alteração seguinte do mesmo objeto: fica o "antes" desta e o "depois"
            /// da seguinte. Quem chama garante que é o mesmo objeto.
            pub(crate) fn absorver(&mut self, seguinte: Alteracao) {
                match (self, seguinte) {
                    (Alteracao::Meta { depois, .. }, Alteracao::Meta { depois: novo, .. }) => {
                        *depois = novo;
                    }
                    $(
                        (Alteracao::$variante(e), Alteracao::$variante(novo)) => {
                            e.depois = novo.depois;
                        }
                    )*
                    // Objetos diferentes: quem chama nunca junta (ver `Registro::fundir`).
                    _ => {}
                }
            }

            /// Volta o objeto ao "antes" nos dados.
            pub(crate) fn restaurar_antes(&self, d: &mut Dados) {
                match self {
                    Alteracao::Meta { antes, .. } => d.meta = antes.clone(),
                    $( Alteracao::$variante(e) => e.restaurar_antes(d), )*
                }
            }

            /// Copia o estado atual do objeto para o "depois".
            pub(crate) fn preencher_depois(&mut self, d: &Dados) {
                match self {
                    Alteracao::Meta { depois, .. } => *depois = d.meta.clone(),
                    $( Alteracao::$variante(e) => e.preencher_depois(d), )*
                }
            }

            /// Aplica dentro de uma transação, conferindo que o estado atual é o "antes".
            pub(crate) fn aplicar(&self, tx: &mut Tx<'_>) -> Result<(), Erro> {
                match self {
                    Alteracao::Meta { antes, depois } => {
                        if tx.projeto().meta() != antes {
                            return Err(Erro::RegistroNaoConfere {
                                objeto: IdQualquer::meta(),
                            });
                        }
                        let depois = depois.clone();
                        tx.alterar_meta(|m| *m = depois);
                        Ok(())
                    }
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
}
