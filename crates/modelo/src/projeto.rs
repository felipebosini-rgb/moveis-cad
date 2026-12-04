//! O projeto: dados gerais e todas as tabelas.

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::ambiente::{Abertura, Ambiente, Parede};
use crate::apresentacao::{Cena, Desenho2D, Etiqueta};
use crate::aviso::AvisoAceito;
use crate::catalogo::{ItemFerragem, Material};
use crate::chapa::Chapa;
use crate::erro::Erro;
use crate::id::Id;
use crate::malha::{ObjetoMalha, Recurso};
use crate::movel::{FerragemAplicada, Movel};
use crate::objeto::{IdQualquer, Objeto};
use crate::registro::Registro;
use crate::tabela::Tabela;
use crate::validacao;

/// Versão do formato que este programa grava e abre. Sobe a cada mudança de estrutura; a
/// conversão de arquivos antigos é do pacote `arquivo`, antes de chegar ao modelo.
pub const VERSAO_FORMATO: u32 = 1;

/// Dados gerais do projeto.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub nome: String,
    pub cliente: Option<String>,
    /// Código do projeto no Marcenaria App.
    pub codigo_marcenaria_app: Option<String>,
    /// Precisa ser igual a [`VERSAO_FORMATO`].
    pub versao_formato: u32,
}

/// O conteúdo do projeto. Fica escondido atrás de [`Projeto`] para que nada mude fora de uma
/// transação.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dados {
    pub(crate) meta: Meta,
    pub(crate) ambientes: Tabela<Ambiente>,
    pub(crate) paredes: Tabela<Parede>,
    pub(crate) aberturas: Tabela<Abertura>,
    pub(crate) moveis: Tabela<Movel>,
    pub(crate) chapas: Tabela<Chapa>,
    pub(crate) ferragens: Tabela<FerragemAplicada>,
    pub(crate) malhas: Tabela<ObjetoMalha>,
    pub(crate) materiais: Tabela<Material>,
    pub(crate) itens_ferragem: Tabela<ItemFerragem>,
    pub(crate) desenhos: Tabela<Desenho2D>,
    pub(crate) cenas: Tabela<Cena>,
    pub(crate) etiquetas: Tabela<Etiqueta>,
    pub(crate) recursos: Tabela<Recurso>,
    pub(crate) avisos_aceitos: Tabela<AvisoAceito>,
}

/// O projeto: uma obra inteira, com todas as tabelas de objetos.
///
/// Por fora é só leitura. **O único caminho para alterar é [`Projeto::transacao`]** (e
/// [`Projeto::aplicar`], que reaplica um registro dentro de uma transação). Um `Projeto`
/// existente é sempre válido.
///
/// Serializa inteiro como um objeto JSON com `meta` e uma chave por tabela. Ao ler, passa
/// pela mesma validação da transação e recusa versão de formato diferente de
/// [`VERSAO_FORMATO`].
#[derive(Clone, Debug, PartialEq)]
pub struct Projeto {
    pub(crate) dados: Dados,
}

impl Projeto {
    /// Projeto vazio, na versão atual do formato.
    pub fn novo(nome: impl Into<String>) -> Self {
        Projeto {
            dados: Dados {
                meta: Meta {
                    nome: nome.into(),
                    cliente: None,
                    codigo_marcenaria_app: None,
                    versao_formato: VERSAO_FORMATO,
                },
                ambientes: Tabela::default(),
                paredes: Tabela::default(),
                aberturas: Tabela::default(),
                moveis: Tabela::default(),
                chapas: Tabela::default(),
                ferragens: Tabela::default(),
                malhas: Tabela::default(),
                materiais: Tabela::default(),
                itens_ferragem: Tabela::default(),
                desenhos: Tabela::default(),
                cenas: Tabela::default(),
                etiquetas: Tabela::default(),
                recursos: Tabela::default(),
                avisos_aceitos: Tabela::default(),
            },
        }
    }

    pub fn meta(&self) -> &Meta {
        &self.dados.meta
    }
    pub fn ambientes(&self) -> &Tabela<Ambiente> {
        &self.dados.ambientes
    }
    pub fn paredes(&self) -> &Tabela<Parede> {
        &self.dados.paredes
    }
    pub fn aberturas(&self) -> &Tabela<Abertura> {
        &self.dados.aberturas
    }
    pub fn moveis(&self) -> &Tabela<Movel> {
        &self.dados.moveis
    }
    pub fn chapas(&self) -> &Tabela<Chapa> {
        &self.dados.chapas
    }
    pub fn ferragens(&self) -> &Tabela<FerragemAplicada> {
        &self.dados.ferragens
    }
    pub fn malhas(&self) -> &Tabela<ObjetoMalha> {
        &self.dados.malhas
    }
    pub fn materiais(&self) -> &Tabela<Material> {
        &self.dados.materiais
    }
    pub fn itens_ferragem(&self) -> &Tabela<ItemFerragem> {
        &self.dados.itens_ferragem
    }
    pub fn desenhos(&self) -> &Tabela<Desenho2D> {
        &self.dados.desenhos
    }
    pub fn cenas(&self) -> &Tabela<Cena> {
        &self.dados.cenas
    }
    pub fn etiquetas(&self) -> &Tabela<Etiqueta> {
        &self.dados.etiquetas
    }
    pub fn recursos(&self) -> &Tabela<Recurso> {
        &self.dados.recursos
    }
    pub fn avisos_aceitos(&self) -> &Tabela<AvisoAceito> {
        &self.dados.avisos_aceitos
    }

    /// A tabela de um tipo, de forma genérica (`projeto.tabela::<Chapa>()`).
    pub fn tabela<T: Objeto>(&self) -> &Tabela<T> {
        T::tabela(&self.dados)
    }

    /// Um objeto de qualquer tabela pelo identificador.
    pub fn obter<T: Objeto>(&self, id: Id<T>) -> Option<&T> {
        T::tabela(&self.dados).obter(id)
    }

    /// Se o objeto existe, qualquer que seja a tabela.
    pub fn existe(&self, objeto: IdQualquer) -> bool {
        self.dados.existe(objeto)
    }

    /// Chapas de um móvel, em ordem de identificador.
    pub fn chapas_do_movel(&self, movel: Id<Movel>) -> impl Iterator<Item = (Id<Chapa>, &Chapa)> {
        self.dados
            .chapas
            .iter()
            .filter(move |(_, c)| c.movel == movel)
    }

    /// Ferragens de um móvel, em ordem de identificador.
    pub fn ferragens_do_movel(
        &self,
        movel: Id<Movel>,
    ) -> impl Iterator<Item = (Id<FerragemAplicada>, &FerragemAplicada)> {
        self.dados
            .ferragens
            .iter()
            .filter(move |(_, f)| f.movel == movel)
    }

    /// Confere todas as regras de validação. Um `Projeto` construído por este pacote é
    /// sempre válido; o método existe para testes e diagnóstico.
    pub fn validar(&self) -> Result<(), Erro> {
        validacao::validar(&self.dados)
    }

    /// Reaplica um registro (refazer, recuperação, sincronização), dentro de uma transação
    /// com o mesmo nome: cada objeto precisa estar no estado "antes" do registro, senão nada
    /// muda e o erro é [`Erro::RegistroNaoConfere`]. O resultado passa pela validação.
    /// Devolve o registro da transação feita.
    pub fn aplicar(&mut self, registro: &Registro) -> Result<Registro, Erro> {
        self.transacao(&registro.nome, |tx| {
            for alteracao in &registro.alteracoes {
                alteracao.aplicar(tx)?;
            }
            Ok(())
        })
        .map(|((), feito)| feito)
    }
}

impl Serialize for Projeto {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.dados.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Projeto {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let dados = Dados::deserialize(d)?;
        validacao::validar(&dados).map_err(D::Error::custom)?;
        Ok(Projeto { dados })
    }
}
