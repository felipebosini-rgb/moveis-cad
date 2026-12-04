//! Erro do modelo: transação recusada, validação, registro que não confere.

use std::fmt;

use crate::ambiente::Parede;
use crate::catalogo::Material;
use crate::chave::Chave;
use crate::id::Id;
use crate::medida::Medida;
use crate::movel::Movel;
use crate::objeto::IdQualquer;

/// Tipo de material que um campo exige.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TipoEsperado {
    Chapa,
    Fita,
}

impl fmt::Display for TipoEsperado {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TipoEsperado::Chapa => "chapa",
            TipoEsperado::Fita => "fita",
        })
    }
}

/// Por que uma operação no modelo foi recusada. A mensagem (`Display`) é em português e
/// pode ir para o usuário.
///
/// O `campo` dos erros de validação é o caminho do campo dentro do objeto, por exemplo
/// `fitas.c1`, `usinagens[2].diametro` ou `receita.frentes[0].dobradica`.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Erro {
    /// Um campo aponta para um objeto que não existe.
    ReferenciaInexistente {
        objeto: IdQualquer,
        campo: String,
        alvo: IdQualquer,
    },
    /// A transação removeu um objeto que outro ainda usa.
    ObjetoReferenciado {
        objeto: IdQualquer,
        referenciado_por: IdQualquer,
        campo: String,
    },
    /// A operação pediu um objeto que não existe.
    ObjetoInexistente { objeto: IdQualquer },
    /// Inserção com um identificador que já existe.
    IdRepetido { objeto: IdQualquer },
    /// O material existe, mas é do tipo errado para o campo.
    TipoDeMaterialErrado {
        objeto: IdQualquer,
        campo: String,
        material: Id<Material>,
        esperado: TipoEsperado,
    },
    /// Medida que não pode ser negativa.
    MedidaNegativa {
        objeto: IdQualquer,
        campo: String,
        valor: Medida,
    },
    /// Número decimal não finito (não cabe no JSON).
    NumeroInvalido { objeto: IdQualquer, campo: String },
    /// Dois nós da receita com o mesmo número.
    NoRepetido { movel: Id<Movel>, no: u32 },
    /// Nó da receita com número igual ou maior que o contador `proximo_no`.
    NoForaDoContador {
        movel: Id<Movel>,
        no: u32,
        proximo_no: u32,
    },
    /// Frente que cobre um nó que não é vão do interior.
    NoDeVaoInexistente {
        movel: Id<Movel>,
        frente: u32,
        no: u32,
    },
    /// Dois objetos gerados do mesmo móvel com a mesma chave.
    ChaveRepetida {
        movel: Id<Movel>,
        objeto: IdQualquer,
        chave: Chave,
    },
    /// Ajuste com uma mudança que não serve ao tipo de alvo (por exemplo trocar o item de
    /// uma chapa).
    AjusteIncompativel {
        movel: Id<Movel>,
        indice: usize,
        mudanca: &'static str,
        alvo: &'static str,
    },
    /// Móvel encostado em parede de outro ambiente.
    ParedeDeOutroAmbiente {
        movel: Id<Movel>,
        parede: Id<Parede>,
    },
    /// Versão do formato diferente da que este programa entende.
    VersaoDeFormato { encontrada: u32, esperada: u32 },
    /// Ao aplicar um registro, o estado atual de um objeto não era o "antes" do registro.
    RegistroNaoConfere { objeto: IdQualquer },
    /// Recusa vinda do código que chamou a transação.
    Recusado(String),
}

impl Erro {
    /// Põe um prefixo no caminho do campo (por exemplo `usinagens[3]`), quando o erro tem
    /// campo.
    pub(crate) fn prefixar_campo(mut self, prefixo: &str) -> Self {
        match &mut self {
            Erro::ReferenciaInexistente { campo, .. }
            | Erro::ObjetoReferenciado { campo, .. }
            | Erro::TipoDeMaterialErrado { campo, .. }
            | Erro::MedidaNegativa { campo, .. }
            | Erro::NumeroInvalido { campo, .. } => {
                *campo = if campo.is_empty() {
                    prefixo.to_owned()
                } else {
                    format!("{prefixo}.{campo}")
                };
            }
            _ => {}
        }
        self
    }
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Erro::ReferenciaInexistente {
                objeto,
                campo,
                alvo,
            } => write!(
                f,
                "{objeto}: o campo {campo} aponta para {alvo}, que não existe"
            ),
            Erro::ObjetoReferenciado {
                objeto,
                referenciado_por,
                campo,
            } => write!(
                f,
                "não é possível remover {objeto}: ainda é usado por {referenciado_por} (campo {campo})"
            ),
            Erro::ObjetoInexistente { objeto } => write!(f, "{objeto} não existe"),
            Erro::IdRepetido { objeto } => write!(f, "já existe {objeto}"),
            Erro::TipoDeMaterialErrado {
                objeto,
                campo,
                material,
                esperado,
            } => write!(
                f,
                "{objeto}: o campo {campo} precisa de material do tipo {esperado}, mas o material {material} não é"
            ),
            Erro::MedidaNegativa {
                objeto,
                campo,
                valor,
            } => write!(
                f,
                "{objeto}: o campo {campo} não pode ser negativo ({valor})"
            ),
            Erro::NumeroInvalido { objeto, campo } => {
                write!(f, "{objeto}: o campo {campo} não é um número válido")
            }
            Erro::NoRepetido { movel, no } => {
                write!(f, "móvel {movel}: a receita usa o nó {no} mais de uma vez")
            }
            Erro::NoForaDoContador {
                movel,
                no,
                proximo_no,
            } => write!(
                f,
                "móvel {movel}: o nó {no} não é menor que o contador de nós da receita ({proximo_no})"
            ),
            Erro::NoDeVaoInexistente { movel, frente, no } => write!(
                f,
                "móvel {movel}: a frente {frente} cobre o nó {no}, que não é um vão do interior"
            ),
            Erro::ChaveRepetida {
                movel,
                objeto,
                chave,
            } => write!(
                f,
                "móvel {movel}: {objeto} repete a chave \"{chave}\" de outro objeto gerado"
            ),
            Erro::AjusteIncompativel {
                movel,
                indice,
                mudanca,
                alvo,
            } => write!(
                f,
                "móvel {movel}: o ajuste {indice} ({mudanca}) não serve para {alvo}"
            ),
            Erro::ParedeDeOutroAmbiente { movel, parede } => write!(
                f,
                "móvel {movel}: a parede {parede} em que ele encosta é de outro ambiente"
            ),
            Erro::VersaoDeFormato {
                encontrada,
                esperada,
            } => write!(
                f,
                "versão do formato {encontrada} diferente da que este programa abre ({esperada})"
            ),
            Erro::RegistroNaoConfere { objeto } => write!(
                f,
                "o registro não confere com o estado atual de {objeto}; nada foi alterado"
            ),
            Erro::Recusado(motivo) => write!(f, "operação recusada: {motivo}"),
        }
    }
}

impl std::error::Error for Erro {}
