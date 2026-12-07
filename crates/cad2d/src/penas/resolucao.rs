//! Do nome que a prancha guarda (`Prancha::tabela_de_penas`) à tabela de penas que vale.
//!
//! A ordem da busca: as três [prontas](super::prontas) primeiro (os nomes delas são reservados), depois as
//! tabelas da empresa ([`TabelasDaEmpresa`]). **Nunca falha e nunca entra em pânico**: nome
//! ausente vale a tabela padrão ("Axiordos ABNT") sem aviso; nome que não existe, ou que existe
//! mas a tabela da empresa não passa na validação, vale a padrão **com um aviso** em português
//! para a tela ou o PDF mostrar.
//!
//! # Tabelas da empresa
//!
//! Não existe hoje uma configuração da empresa gravável no projeto (os perfis de saída e os
//! padrões de chapa ainda não têm tela de configuração). Por isso este módulo só define o **tipo
//! serializável** [`TabelasDaEmpresa`] (JSON com `serde`) e a função de resolução; **gravar e
//! carregar a pasta da empresa, e importar um `.ctb` para ela, ficam para o 6C**. Nada disso
//! entra no `.axarq`, e a versão do formato não muda.

use serde::{Deserialize, Serialize};

use super::prontas::{self, e_tabela_pronta, tabela_abnt};
use super::{ErroDaTabela, TabelaDePenas};

/// Máximo de tabelas da empresa.
pub const MAX_TABELAS_DA_EMPRESA: usize = 64;

/// De onde veio a tabela resolvida.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrigemDaTabela {
    /// Uma das três prontas, pelo nome.
    Pronta,
    /// Uma tabela da empresa, pelo nome.
    DaEmpresa,
    /// A prancha não escolheu tabela: vale a padrão, sem aviso.
    PadraoSemEscolha,
    /// O nome não existe (ou a tabela da empresa é inválida): vale a padrão, com aviso.
    PadraoPorFalta,
}

/// O resultado de [`resolver_tabela`].
#[derive(Clone, Debug, PartialEq)]
pub struct TabelaResolvida {
    pub tabela: TabelaDePenas,
    pub origem: OrigemDaTabela,
    /// Mensagem para o usuário, só em [`OrigemDaTabela::PadraoPorFalta`].
    pub aviso: Option<String>,
}

/// As tabelas de penas da empresa (configuração; serializável).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TabelasDaEmpresa {
    #[serde(default)]
    pub tabelas: Vec<TabelaDePenas>,
}

/// Por que a configuração de tabelas da empresa não vale.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum ErroDasTabelasDaEmpresa {
    /// Mais de [`MAX_TABELAS_DA_EMPRESA`].
    Demais { maximo: usize },
    /// Uma tabela não passa em [`TabelaDePenas::validar`].
    TabelaInvalida { nome: String, erro: ErroDaTabela },
    /// Duas tabelas com o mesmo nome (sem diferenciar maiúsculas).
    NomeRepetido { nome: String },
    /// O nome é de uma tabela pronta (reservado).
    NomeReservado { nome: String },
}

impl std::fmt::Display for ErroDasTabelasDaEmpresa {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Demais { maximo } => {
                write!(f, "a empresa pode ter no máximo {maximo} tabelas de penas")
            }
            Self::TabelaInvalida { nome, erro } => write!(f, "tabela \"{nome}\": {erro}"),
            Self::NomeRepetido { nome } => {
                write!(f, "duas tabelas de penas com o nome \"{nome}\"")
            }
            Self::NomeReservado { nome } => write!(
                f,
                "\"{nome}\" é o nome de uma tabela pronta; escolha outro nome"
            ),
        }
    }
}

impl std::error::Error for ErroDasTabelasDaEmpresa {}

impl TabelasDaEmpresa {
    /// Confere a configuração inteira (para a tela de configuração do 6C chamar antes de gravar).
    pub fn validar(&self) -> Result<(), ErroDasTabelasDaEmpresa> {
        use ErroDasTabelasDaEmpresa as E;
        if self.tabelas.len() > MAX_TABELAS_DA_EMPRESA {
            return Err(E::Demais {
                maximo: MAX_TABELAS_DA_EMPRESA,
            });
        }
        for (i, t) in self.tabelas.iter().enumerate() {
            t.validar().map_err(|erro| E::TabelaInvalida {
                nome: t.nome.clone(),
                erro,
            })?;
            if e_tabela_pronta(&t.nome) {
                return Err(E::NomeReservado {
                    nome: t.nome.clone(),
                });
            }
            if self.tabelas[..i]
                .iter()
                .any(|o| modelo::mesmo_nome(o.nome.trim(), t.nome.trim()))
            {
                return Err(E::NomeRepetido {
                    nome: t.nome.clone(),
                });
            }
        }
        Ok(())
    }
}

/// A tabela padrão, a que vale quando a prancha não escolhe ou escolhe uma que não existe:
/// "Axiordos ABNT".
pub fn tabela_padrao() -> TabelaDePenas {
    tabela_abnt()
}

/// Acha a tabela de penas de uma prancha pelo nome (`Prancha::tabela_de_penas`).
///
/// `None` ou nome em branco: a padrão, sem aviso. Nome que não é de nenhuma pronta nem da empresa:
/// a padrão, com aviso. Tabela da empresa inválida: a padrão, com aviso que diz o motivo. Só as
/// tabelas da empresa que passam em [`TabelaDePenas::validar`] são usadas.
pub fn resolver_tabela(nome: Option<&str>, da_empresa: &[TabelaDePenas]) -> TabelaResolvida {
    let nome = match nome.map(str::trim) {
        None | Some("") => {
            return TabelaResolvida {
                tabela: tabela_padrao(),
                origem: OrigemDaTabela::PadraoSemEscolha,
                aviso: None,
            };
        }
        Some(n) => n,
    };
    if let Some(t) = prontas::tabelas_prontas()
        .into_iter()
        .find(|t| modelo::mesmo_nome(&t.nome, nome))
    {
        return TabelaResolvida {
            tabela: t,
            origem: OrigemDaTabela::Pronta,
            aviso: None,
        };
    }
    let padrao = |aviso: String| TabelaResolvida {
        tabela: tabela_padrao(),
        origem: OrigemDaTabela::PadraoPorFalta,
        aviso: Some(aviso),
    };
    match da_empresa
        .iter()
        .find(|t| modelo::mesmo_nome(t.nome.trim(), nome))
    {
        Some(t) => match t.validar() {
            Ok(()) => TabelaResolvida {
                tabela: t.clone(),
                origem: OrigemDaTabela::DaEmpresa,
                aviso: None,
            },
            Err(e) => padrao(format!(
                "A tabela de penas \"{nome}\" é inválida ({e}); a prancha sai com \"{}\".",
                prontas::NOME_ABNT
            )),
        },
        None => padrao(format!(
            "A tabela de penas \"{nome}\" não existe; a prancha sai com \"{}\".",
            prontas::NOME_ABNT
        )),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::penas::prontas::{NOME_ABNT, NOME_CORES_DO_DESENHO, NOME_MONOCROMATICA};
    use crate::penas::{CorDaPena, EspessuraDaPena, Pena};

    fn da_empresa(nome: &str) -> TabelaDePenas {
        TabelaDePenas::uniforme(
            nome,
            "",
            Pena {
                cor: CorDaPena::Fixa(0x333333),
                espessura: EspessuraDaPena::Mm(0.4),
                intensidade: 80,
            },
        )
    }

    #[test]
    fn sem_nome_vale_a_padrao_sem_aviso() {
        for n in [None, Some(""), Some("   ")] {
            let r = resolver_tabela(n, &[]);
            assert_eq!(r.origem, OrigemDaTabela::PadraoSemEscolha);
            assert_eq!(r.aviso, None);
            assert_eq!(r.tabela.nome, NOME_ABNT);
        }
    }

    #[test]
    fn acha_as_prontas_sem_diferenciar_maiusculas() {
        for n in [NOME_ABNT, NOME_MONOCROMATICA, NOME_CORES_DO_DESENHO] {
            let r = resolver_tabela(Some(n), &[]);
            assert_eq!(r.origem, OrigemDaTabela::Pronta);
            assert_eq!(r.tabela.nome, n);
        }
        let r = resolver_tabela(Some(" monocromática "), &[]);
        assert_eq!(r.tabela.nome, NOME_MONOCROMATICA);
    }

    #[test]
    fn acha_a_da_empresa_e_a_pronta_tem_prioridade() {
        let t = [da_empresa("Executivo"), da_empresa(NOME_ABNT)];
        let r = resolver_tabela(Some("executivo"), &t);
        assert_eq!(r.origem, OrigemDaTabela::DaEmpresa);
        assert_eq!(r.tabela.nome, "Executivo");
        let r = resolver_tabela(Some(NOME_ABNT), &t);
        assert_eq!(r.origem, OrigemDaTabela::Pronta);
        assert_eq!(r.tabela.penas[0].cor, CorDaPena::PRETO);
    }

    #[test]
    fn nome_que_nao_existe_cai_na_padrao_com_aviso() {
        let r = resolver_tabela(Some("Sumiu"), &[da_empresa("Outra")]);
        assert_eq!(r.origem, OrigemDaTabela::PadraoPorFalta);
        assert_eq!(r.tabela.nome, NOME_ABNT);
        let aviso = r.aviso.expect("aviso");
        assert!(
            aviso.contains("Sumiu") && aviso.contains("não existe"),
            "{aviso}"
        );
    }

    #[test]
    fn tabela_da_empresa_invalida_cai_na_padrao_com_o_motivo() {
        let mut ruim = da_empresa("Ruim");
        ruim.penas[10].intensidade = 150;
        let mut curta = da_empresa("Curta");
        curta.penas.truncate(3);
        for nome in ["Ruim", "Curta"] {
            let r = resolver_tabela(Some(nome), &[ruim.clone(), curta.clone()]);
            assert_eq!(r.origem, OrigemDaTabela::PadraoPorFalta);
            assert_eq!(r.tabela.nome, NOME_ABNT);
            assert!(r.aviso.unwrap().contains("inválida"));
        }
    }

    #[test]
    fn configuracao_da_empresa_valida_nomes_e_ida_e_volta_em_json() {
        let ok = TabelasDaEmpresa {
            tabelas: vec![da_empresa("A"), da_empresa("B")],
        };
        assert_eq!(ok.validar(), Ok(()));
        let json = serde_json::to_string(&ok).unwrap();
        let volta: TabelasDaEmpresa = serde_json::from_str(&json).unwrap();
        assert_eq!(volta, ok);
        let sem_campo: TabelasDaEmpresa = serde_json::from_str("{}").unwrap();
        assert!(sem_campo.tabelas.is_empty());

        let repetida = TabelasDaEmpresa {
            tabelas: vec![da_empresa("A"), da_empresa("a")],
        };
        assert!(matches!(
            repetida.validar(),
            Err(ErroDasTabelasDaEmpresa::NomeRepetido { .. })
        ));
        let reservada = TabelasDaEmpresa {
            tabelas: vec![da_empresa("axiordos abnt")],
        };
        assert!(matches!(
            reservada.validar(),
            Err(ErroDasTabelasDaEmpresa::NomeReservado { .. })
        ));
        let demais = TabelasDaEmpresa {
            tabelas: (0..=MAX_TABELAS_DA_EMPRESA)
                .map(|i| da_empresa(&format!("T{i}")))
                .collect(),
        };
        assert!(matches!(
            demais.validar(),
            Err(ErroDasTabelasDaEmpresa::Demais { .. })
        ));
        let mut invalida = da_empresa("X");
        invalida.penas[0].espessura = EspessuraDaPena::Mm(f64::NAN);
        let c = TabelasDaEmpresa {
            tabelas: vec![invalida],
        };
        assert!(matches!(
            c.validar(),
            Err(ErroDasTabelasDaEmpresa::TabelaInvalida { .. })
        ));
    }
}
