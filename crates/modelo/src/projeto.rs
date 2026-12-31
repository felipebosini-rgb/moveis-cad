//! O projeto: dados gerais e todas as tabelas.

use std::collections::{BTreeMap, BTreeSet};

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::ambiente::{Abertura, Ambiente, Parede};
use crate::apresentacao::{Cena, Desenho2D, DonoDesenho, Etiqueta};
use crate::aviso::AvisoAceito;
use crate::catalogo::{ItemFerragem, Material};
use crate::chapa::Chapa;
use crate::construcao::{Cobertura, Comodo, Escada, Forro, Laje, Nivel, Pilar, Piso, Ponto, Viga};
use crate::eletroduto::Eletroduto;
use crate::erro::Erro;
use crate::id::Id;
use crate::livre::ObjetoLivre;
use crate::malha::{ObjetoMalha, Recurso};
use crate::movel::{FerragemAplicada, Movel};
use crate::objeto::{IdQualquer, Objeto};
use crate::ponte::{AprovacaoDaPonte, ItemDaPonte, JustificativaDaPonte, Remessa};
use crate::prancha::Prancha;
use crate::registro::Registro;
use crate::tabela::Tabela;
use crate::validacao;
use crate::vista::DefinicaoDeVista;

/// Versão do formato que este programa grava e abre. Sobe a cada mudança de estrutura; a
/// conversão de arquivos antigos é do pacote `arquivo`, antes de chegar ao modelo.
///
/// A versão 24 traz o crédito do objeto do acervo (`ObjetoMalha::credito`, a CC-BY 4.0 exige
/// autor e link junto do objeto). Um programa antigo ignora o campo e o apagaria ao salvar, sem
/// aviso. A versão 24 também cobre as receitas paramétricas de objetos (`ObjetoMalha::parametrico`),
/// que um programa antigo apagaria do mesmo jeito.
///
/// A versão 25 traz as medidas travadas do cômodo (`Comodo::medidas_travadas`, as medidas conferidas
/// na obra). Um programa antigo ignoraria o campo e o apagaria ao salvar, sem aviso, e a conferência
/// da obra se perderia.
///
/// A versão 26 traz a vista de detalhamento de marcenaria (`TipoDaVista::DetalheDeMarcenaria`, com
/// `ConteudoDaMarcenaria`) e a ligação de cota a um canto de chapa (`ReferenciaObjeto::Chapa`). Um
/// programa antigo não conhece a vista nem a referência e recusaria o JSON; a subida faz a recusa
/// ser clara, pela versão.
///
/// A versão 27 traz `ObjetoMalha::arquivo_original` ([`ArquivoRecebido`]), a impressão digital do arquivo
/// que a pessoa trouxe (nome, tamanho e SHA-256). Um programa antigo o apagaria ao salvar, e a origem do
/// bloco se perderia.
///
/// A versão 28 traz a pintura do modelo livre: a face cita um material do projeto pelo nome
/// `mat-projeto:<id>` na geometria ([`crate::PREFIXO_DO_MATERIAL_DO_PROJETO`]). Um programa antigo não
/// sabe que a face cita o material: a Faxina dele o apagaria, e a pintura se perderia.
///
/// A versão 29 traz o caminho da tubulação do ponto (`Ponto::cano`) e os tipos `RegistroDeAgua` e
/// `RegistroDeGas`. Um programa antigo ignoraria o caminho e o apagaria ao salvar, e não conhece os tipos;
/// a subida faz a recusa ser clara, pela versão.
///
/// A versão 30 traz a tabela de eletrodutos (`Dados::eletrodutos`, ligação de dois pontos na planta), a
/// potência e as letras de comando do ponto (`Ponto::potencia_w` e `Ponto::comandos`), o tipo de ponto
/// `Quadro` (QD), os quatro conteúdos de planta `luz`, `forca`, `dados_e_tv` e `hidraulica` e a opção do caderno de
/// dados e TV em folha própria. Um programa antigo ignoraria esses
/// campos e os apagaria ao salvar, e não conhece o tipo `quadro`; a subida faz a recusa ser clara, pela
/// versão.
///
/// A versão 31 traz as quatro tabelas da ponte com o arquiteto: as remessas (`Dados::remessas`, o arquivo 3D
/// recebido com o encaixe na obra), os itens (`Dados::itens_da_ponte`, a ligação bloco-móvel), as justificativas
/// (`Dados::justificativas_da_ponte`) e as aprovações (`Dados::aprovacoes_da_ponte`). Um programa antigo as
/// apagaria ao salvar, e a conferência com o arquiteto se perderia; a subida faz a recusa ser clara, pela versão.
pub const VERSAO_FORMATO: u32 = 31;

/// Dados gerais do projeto.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub nome: String,
    pub cliente: Option<String>,
    /// Códigos do projeto em sistemas externos (orçamento, ERP, produção), por nome do
    /// sistema: `{"marcenaria_app": "PRJ-0001"}`. O programa é vendido a várias marcenarias,
    /// cada uma com os seus sistemas; o nome do sistema é livre (minúsculas sem acento por
    /// convenção) e nenhum é obrigatório. O mesmo vale para materiais e itens de ferragem.
    pub codigos_externos: BTreeMap<String, String>,
    /// Precisa ser igual a [`VERSAO_FORMATO`].
    pub versao_formato: u32,
    /// Próximo número fixo de móvel livre (ver [`Movel::numero`](crate::Movel::numero)). Só
    /// cresce: número de móvel nunca é reaproveitado. A validação exige `>= 1` e maior que o
    /// número de todo móvel. Ausente no JSON vale `1`, e `1` não é gravado.
    #[serde(
        default = "contador_inicial_de_moveis",
        skip_serializing_if = "contador_de_moveis_inicial"
    )]
    pub proximo_numero_movel: u32,
    /// Próximo código fixo de ambiente livre (ver [`Ambiente::codigo`](crate::Ambiente::codigo)).
    /// Só cresce. A validação exige `>= 1` e maior que o código de todo ambiente. Ausente no
    /// JSON vale `1`, e `1` não é gravado.
    #[serde(
        default = "contador_inicial_de_moveis",
        skip_serializing_if = "contador_de_moveis_inicial"
    )]
    pub proximo_codigo_ambiente: u32,
    /// Endereço da obra (campo `ENDERECO` do carimbo das pranchas). Ausente no JSON quando não
    /// há, então um projeto sem endereço grava o mesmo JSON de antes da versão 4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endereco: Option<String>,
    /// Responsável técnico (campo `RESPONSAVEL` do carimbo das pranchas). Ausente no JSON
    /// quando não há.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub responsavel: Option<String>,
    /// Céu do modo Realista escolhido do acervo. Ausente: o padrão do programa. Ausente no JSON
    /// quando o projeto não escolheu nada, então um projeto sem céu grava o mesmo JSON de antes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ceu_realista: Option<CeuDoProjeto>,
    /// Opção do caderno: dados e TV saem numa folha própria. Desligada (padrão), dados e TV saem na folha
    /// de força. Decisão do Felipe, em 28/12/2026. Ausente no JSON vale `false`, e `false` não é gravado.
    #[serde(default, skip_serializing_if = "folha_propria_desligada")]
    pub dados_e_tv_em_folha_propria: bool,
}

fn folha_propria_desligada(ligada: &bool) -> bool {
    !*ligada
}

/// O céu do modo Realista que o projeto guarda: só o id do item do acervo (a imagem do céu não vai
/// para o arquivo, são uns 6 MB por céu) e o giro. Se o acervo não tiver o item, o Realista usa o céu
/// embutido e avisa.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CeuDoProjeto {
    /// Id do item do acervo (categoria `ceu`, ex.: `polyhaven/quarry_01`), ou `None` para o céu
    /// calculado pelo sol (o modelo procedural).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acervo: Option<String>,
    /// Giro do céu em graus, sentido horário, de 0 a 360 (sem incluir 360). Ausente vale 0.
    #[serde(default, skip_serializing_if = "rotacao_zero")]
    pub rotacao_graus: f64,
}

/// Quantos caracteres cabem no id de um céu do acervo.
pub const MAX_CARACTERES_DO_CEU: usize = 100;

fn rotacao_zero(rotacao: &f64) -> bool {
    *rotacao == 0.0
}

fn contador_inicial_de_moveis() -> u32 {
    1
}

fn contador_de_moveis_inicial(contador: &u32) -> bool {
    *contador == 1
}

/// O conteúdo do projeto. Fica escondido atrás de [`Projeto`] para que nada mude fora de uma
/// transação.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dados {
    pub(crate) meta: Meta,
    pub(crate) niveis: Tabela<Nivel>,
    pub(crate) ambientes: Tabela<Ambiente>,
    pub(crate) paredes: Tabela<Parede>,
    pub(crate) aberturas: Tabela<Abertura>,
    pub(crate) comodos: Tabela<Comodo>,
    pub(crate) pisos: Tabela<Piso>,
    pub(crate) forros: Tabela<Forro>,
    #[serde(default, skip_serializing_if = "Tabela::is_empty")]
    pub(crate) pilares: Tabela<Pilar>,
    #[serde(default, skip_serializing_if = "Tabela::is_empty")]
    pub(crate) vigas: Tabela<Viga>,
    #[serde(default, skip_serializing_if = "Tabela::is_empty")]
    pub(crate) lajes: Tabela<Laje>,
    #[serde(default)]
    pub(crate) coberturas: Tabela<Cobertura>,
    #[serde(default)]
    pub(crate) escadas: Tabela<Escada>,
    #[serde(default)]
    pub(crate) pontos: Tabela<Ponto>,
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
    pub(crate) vistas: Tabela<DefinicaoDeVista>,
    pub(crate) pranchas: Tabela<Prancha>,
    /// Modelos livres (ver [`ObjetoLivre`]). Ausente no JSON vale vazia; vazia não é gravada.
    #[serde(default, skip_serializing_if = "Tabela::is_empty")]
    pub(crate) modelos_livres: Tabela<ObjetoLivre>,
    /// Eletrodutos entre pontos de instalação (ver [`Eletroduto`]). Ausente no JSON vale vazia; vazia não é
    /// gravada.
    #[serde(default, skip_serializing_if = "Tabela::is_empty")]
    pub(crate) eletrodutos: Tabela<Eletroduto>,
    /// Remessas do arquiteto (ver [`Remessa`]). Ausente no JSON vale vazia; vazia não é gravada.
    #[serde(default, skip_serializing_if = "Tabela::is_empty")]
    pub(crate) remessas: Tabela<Remessa>,
    /// Itens da conferência com a ponte (ver [`ItemDaPonte`]). Ausente vale vazia; vazia não é gravada.
    #[serde(default, skip_serializing_if = "Tabela::is_empty")]
    pub(crate) itens_da_ponte: Tabela<ItemDaPonte>,
    /// Justificativas da conferência (ver [`JustificativaDaPonte`]). Ausente vale vazia; vazia não é gravada.
    #[serde(default, skip_serializing_if = "Tabela::is_empty")]
    pub(crate) justificativas_da_ponte: Tabela<JustificativaDaPonte>,
    /// Aprovações do arquiteto (ver [`AprovacaoDaPonte`]). Ausente vale vazia; vazia não é gravada.
    #[serde(default, skip_serializing_if = "Tabela::is_empty")]
    pub(crate) aprovacoes_da_ponte: Tabela<AprovacaoDaPonte>,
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
                    codigos_externos: BTreeMap::new(),
                    versao_formato: VERSAO_FORMATO,
                    proximo_numero_movel: contador_inicial_de_moveis(),
                    proximo_codigo_ambiente: contador_inicial_de_moveis(),
                    endereco: None,
                    responsavel: None,
                    ceu_realista: None,
                    dados_e_tv_em_folha_propria: false,
                },
                niveis: Tabela::default(),
                ambientes: Tabela::default(),
                paredes: Tabela::default(),
                aberturas: Tabela::default(),
                comodos: Tabela::default(),
                pisos: Tabela::default(),
                forros: Tabela::default(),
                pilares: Tabela::default(),
                vigas: Tabela::default(),
                lajes: Tabela::default(),
                coberturas: Tabela::default(),
                escadas: Tabela::default(),
                pontos: Tabela::default(),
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
                vistas: Tabela::default(),
                pranchas: Tabela::default(),
                modelos_livres: Tabela::default(),
                eletrodutos: Tabela::default(),
                remessas: Tabela::default(),
                itens_da_ponte: Tabela::default(),
                justificativas_da_ponte: Tabela::default(),
                aprovacoes_da_ponte: Tabela::default(),
            },
        }
    }

    /// Vista só de leitura do projeto (a mesma que [`Tx::projeto`](crate::Tx::projeto) dá
    /// dentro de uma transação). Útil para funções que leem o projeto dentro e fora de
    /// transações.
    pub fn vista(&self) -> VistaProjeto<'_> {
        VistaProjeto { dados: &self.dados }
    }

    pub fn meta(&self) -> &Meta {
        &self.dados.meta
    }
    pub fn niveis(&self) -> &Tabela<Nivel> {
        &self.dados.niveis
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
    pub fn comodos(&self) -> &Tabela<Comodo> {
        &self.dados.comodos
    }
    pub fn pisos(&self) -> &Tabela<Piso> {
        &self.dados.pisos
    }
    pub fn forros(&self) -> &Tabela<Forro> {
        &self.dados.forros
    }
    pub fn pilares(&self) -> &Tabela<Pilar> {
        &self.dados.pilares
    }
    pub fn vigas(&self) -> &Tabela<Viga> {
        &self.dados.vigas
    }
    /// Lajes cuja espessura está fora de 80 a 400 mm. Um arquivo antigo pode ter; a tela deve
    /// avisar ao abrir, sem recusar o arquivo.
    pub fn lajes_fora_da_faixa(&self) -> Vec<Id<Laje>> {
        self.lajes()
            .iter()
            .filter(|(_, l)| !l.espessura_na_faixa())
            .map(|(id, _)| id)
            .collect()
    }

    /// Coberturas com 2 ou mais águas sobre contorno não convexo (S1). Um arquivo antigo pode ter;
    /// a tela deve avisar ao abrir, sem recusar o arquivo.
    pub fn coberturas_nao_convexas_com_varias_aguas(&self) -> Vec<Id<Cobertura>> {
        self.coberturas()
            .iter()
            .filter(|(_, c)| c.contorno_nao_convexo_com_varias_aguas())
            .map(|(id, _)| id)
            .collect()
    }

    /// Coberturas com a beira de uma água cortando o contorno (S6) que não são S1 (esses já estão em
    /// [`Projeto::coberturas_nao_convexas_com_varias_aguas`]). Um arquivo antigo pode ter; a tela deve
    /// avisar ao abrir, sem recusar o arquivo.
    pub fn coberturas_com_beira_cortando_o_contorno(&self) -> Vec<Id<Cobertura>> {
        self.coberturas()
            .iter()
            .filter(|(_, c)| {
                c.beira_corta_o_contorno() && !c.contorno_nao_convexo_com_varias_aguas()
            })
            .map(|(id, _)| id)
            .collect()
    }

    /// Veja [`Projeto::lajes_fora_da_faixa`].
    pub fn lajes(&self) -> &Tabela<Laje> {
        &self.dados.lajes
    }
    pub fn coberturas(&self) -> &Tabela<Cobertura> {
        &self.dados.coberturas
    }
    pub fn escadas(&self) -> &Tabela<Escada> {
        &self.dados.escadas
    }
    pub fn pontos(&self) -> &Tabela<Ponto> {
        &self.dados.pontos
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

    /// Objetos de malha ativos no projeto: exclui os que estão com o bloco inteiro em quarentena.
    ///
    /// Todo consumidor de vista 3D, render, exportação, quantitativos, IFC, listas de peças ou
    /// sugestões deve usar este filtro centralizado em vez de [`Projeto::malhas`].
    pub fn malhas_ativas(&self) -> impl Iterator<Item = (Id<ObjetoMalha>, &ObjetoMalha)> {
        self.vista().malhas_ativas()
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
    /// Diz se o objeto que leva `etiquetas` tem a marca "A DEFINIR" `nome` (uma das
    /// `ETIQUETA_A_DEFINIR_*`): o valor veio do padrão do perfil e ainda não foi confirmado.
    pub fn campo_a_definir(&self, etiquetas: &[Id<Etiqueta>], nome: &str) -> bool {
        etiquetas
            .iter()
            .any(|id| self.etiquetas().obter(*id).is_some_and(|e| e.nome == nome))
    }
    /// Ids das etiquetas de `marcas` (as `ETIQUETA_A_DEFINIR_*`) que o objeto com `etiquetas` leva.
    /// É a lista a tirar do objeto na mesma transação em que o valor é confirmado ou editado.
    pub fn marcas_a_definir(
        &self,
        etiquetas: &[Id<Etiqueta>],
        marcas: &[&str],
    ) -> Vec<Id<Etiqueta>> {
        etiquetas
            .iter()
            .copied()
            .filter(|id| {
                self.etiquetas()
                    .obter(*id)
                    .is_some_and(|e| marcas.contains(&e.nome.as_str()))
            })
            .collect()
    }
    pub fn recursos(&self) -> &Tabela<Recurso> {
        &self.dados.recursos
    }
    pub fn avisos_aceitos(&self) -> &Tabela<AvisoAceito> {
        &self.dados.avisos_aceitos
    }
    pub fn vistas(&self) -> &Tabela<DefinicaoDeVista> {
        &self.dados.vistas
    }
    pub fn pranchas(&self) -> &Tabela<Prancha> {
        &self.dados.pranchas
    }
    /// Os modelos livres do projeto.
    pub fn modelos_livres(&self) -> &Tabela<ObjetoLivre> {
        &self.dados.modelos_livres
    }

    /// Os eletrodutos do projeto.
    pub fn eletrodutos(&self) -> &Tabela<Eletroduto> {
        &self.dados.eletrodutos
    }
    /// As remessas do arquiteto.
    pub fn remessas(&self) -> &Tabela<Remessa> {
        &self.dados.remessas
    }
    /// Os itens da conferência com a ponte.
    pub fn itens_da_ponte(&self) -> &Tabela<ItemDaPonte> {
        &self.dados.itens_da_ponte
    }
    /// As justificativas da conferência.
    pub fn justificativas_da_ponte(&self) -> &Tabela<JustificativaDaPonte> {
        &self.dados.justificativas_da_ponte
    }
    /// As aprovações do arquiteto.
    pub fn aprovacoes_da_ponte(&self) -> &Tabela<AprovacaoDaPonte> {
        &self.dados.aprovacoes_da_ponte
    }

    /// Cópia do projeto com a geometria dos modelos livres vazia. É o que o `projeto.json` leva: a
    /// geometria vai em entrada própria (`modelos_livres/<id>.json`, ver `arquivo`). As células são
    /// `Arc`, então a cópia não duplica o texto da geometria; o custo é a cópia do resto do projeto.
    pub fn sem_geometrias_livres(&self) -> Projeto {
        let mut p = self.clone();
        let ids: Vec<Id<ObjetoLivre>> = p.dados.modelos_livres.ids().collect();
        for id in ids {
            if let Some(objeto) = p.dados.modelos_livres.obter_mut(id) {
                objeto.geometria = crate::GeometriaLivre::vazia();
            }
        }
        p
    }

    /// A tabela de um tipo, de forma genérica (`projeto.tabela::<Chapa>()`).
    pub fn tabela<T: Objeto>(&self) -> &Tabela<T> {
        self.vista().tabela()
    }

    /// Um objeto de qualquer tabela pelo identificador.
    pub fn obter<T: Objeto>(&self, id: Id<T>) -> Option<&T> {
        self.vista().obter(id)
    }

    /// Se o objeto existe, qualquer que seja a tabela.
    pub fn existe(&self, objeto: IdQualquer) -> bool {
        self.dados.existe(objeto)
    }

    /// Chapas de um móvel, em ordem de identificador.
    pub fn chapas_do_movel(&self, movel: Id<Movel>) -> impl Iterator<Item = (Id<Chapa>, &Chapa)> {
        self.vista().chapas_do_movel(movel)
    }

    /// Ferragens de um móvel, em ordem de identificador.
    pub fn ferragens_do_movel(
        &self,
        movel: Id<Movel>,
    ) -> impl Iterator<Item = (Id<FerragemAplicada>, &FerragemAplicada)> {
        self.vista().ferragens_do_movel(movel)
    }

    /// Confere todas as regras de validação. Um `Projeto` construído por este pacote é
    /// sempre válido; o método existe para testes e diagnóstico.
    pub fn validar(&self) -> Result<(), Erro> {
        validacao::validar(&self.dados)
    }

    /// Reaplica um registro (refazer, recuperação, sincronização), dentro de uma transação
    /// com o mesmo nome: cada objeto precisa estar no estado "antes" do registro, senão nada
    /// muda e o erro é [`Erro::RegistroNaoConfere`]. O resultado passa pela validação. Não numera
    /// nada (ver `Projeto::transacao_com`): os números vêm no registro.
    /// Devolve o registro da transação feita.
    pub fn aplicar(&mut self, registro: &Registro) -> Result<Registro, Erro> {
        self.transacao_com(&registro.nome, false, |tx| {
            for alteracao in &registro.alteracoes {
                alteracao.aplicar(tx)?;
            }
            Ok(())
        })
        .map(|((), feito)| feito)
    }
}

/// Vista só de leitura do projeto: as tabelas, [`obter`](Self::obter) e as consultas, sem
/// nenhum caminho para virar um [`Projeto`].
///
/// É o que [`Tx::projeto`](crate::Tx::projeto) devolve: dentro de uma transação o projeto
/// pode estar inválido no meio do caminho, e um `Projeto` existente é sempre válido, então a
/// vista não pode ser clonada para um `Projeto` nem gravada como projeto. Também se obtém de
/// um projeto com [`Projeto::vista`]. É `Copy` (só guarda a referência).
#[derive(Clone, Copy)]
pub struct VistaProjeto<'a> {
    dados: &'a Dados,
}

impl std::fmt::Debug for VistaProjeto<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VistaProjeto")
            .field("nome", &self.dados.meta.nome)
            .finish_non_exhaustive()
    }
}

impl<'a> VistaProjeto<'a> {
    pub(crate) fn de(dados: &'a Dados) -> Self {
        VistaProjeto { dados }
    }

    pub fn meta(self) -> &'a Meta {
        &self.dados.meta
    }
    pub fn niveis(self) -> &'a Tabela<Nivel> {
        &self.dados.niveis
    }
    pub fn ambientes(self) -> &'a Tabela<Ambiente> {
        &self.dados.ambientes
    }
    pub fn paredes(self) -> &'a Tabela<Parede> {
        &self.dados.paredes
    }
    pub fn aberturas(self) -> &'a Tabela<Abertura> {
        &self.dados.aberturas
    }
    pub fn comodos(self) -> &'a Tabela<Comodo> {
        &self.dados.comodos
    }
    pub fn pisos(self) -> &'a Tabela<Piso> {
        &self.dados.pisos
    }
    pub fn forros(self) -> &'a Tabela<Forro> {
        &self.dados.forros
    }
    pub fn pilares(self) -> &'a Tabela<Pilar> {
        &self.dados.pilares
    }
    pub fn vigas(self) -> &'a Tabela<Viga> {
        &self.dados.vigas
    }
    pub fn lajes(self) -> &'a Tabela<Laje> {
        &self.dados.lajes
    }
    pub fn coberturas(self) -> &'a Tabela<Cobertura> {
        &self.dados.coberturas
    }
    pub fn escadas(self) -> &'a Tabela<Escada> {
        &self.dados.escadas
    }
    pub fn pontos(self) -> &'a Tabela<Ponto> {
        &self.dados.pontos
    }
    pub fn moveis(self) -> &'a Tabela<Movel> {
        &self.dados.moveis
    }
    pub fn chapas(self) -> &'a Tabela<Chapa> {
        &self.dados.chapas
    }
    pub fn ferragens(self) -> &'a Tabela<FerragemAplicada> {
        &self.dados.ferragens
    }
    pub fn malhas(self) -> &'a Tabela<ObjetoMalha> {
        &self.dados.malhas
    }

    /// Objetos de malha ativos no projeto: exclui os que estão com o bloco inteiro em quarentena.
    pub fn malhas_ativas(self) -> impl Iterator<Item = (Id<ObjetoMalha>, &'a ObjetoMalha)> {
        self.dados.malhas.iter().filter(|(_, m)| !m.em_quarentena())
    }
    pub fn materiais(self) -> &'a Tabela<Material> {
        &self.dados.materiais
    }

    /// Todo [`Material`] citado por alguma tabela do projeto. É a **única** lista de referências a
    /// material: a Faxina só remove material que não esteja aqui.
    ///
    /// A desestruturação de [`Dados`] não usa `..`: quando uma tabela nova entra, o compilador
    /// obriga a dizer aqui se ela cita material (e, se citar, a percorrer). Dentro de cada tipo,
    /// os campos de material estão listados à mão.
    pub fn materiais_referenciados(self) -> BTreeSet<Id<Material>> {
        let Dados {
            meta: _,
            niveis: _,
            ambientes: _,
            paredes,
            aberturas,
            comodos: _,
            pisos,
            forros,
            pilares,
            vigas,
            lajes,
            coberturas,
            escadas: _,
            pontos: _,
            moveis,
            chapas,
            ferragens: _,
            malhas: _,
            materiais: _,
            itens_ferragem: _,
            desenhos: _,
            cenas: _,
            etiquetas: _,
            recursos: _,
            avisos_aceitos: _,
            vistas: _,
            pranchas: _,
            modelos_livres,
            eletrodutos: _,
            remessas: _,
            itens_da_ponte: _,
            justificativas_da_ponte: _,
            aprovacoes_da_ponte: _,
        } = self.dados;

        let mut citados = BTreeSet::new();
        for (_, parede) in paredes.iter() {
            citados.extend(parede.material_face_esquerda);
            citados.extend(parede.material_face_direita);
        }
        for (_, abertura) in aberturas.iter() {
            citados.extend(abertura.detalhe.as_ref().and_then(|d| d.material));
        }
        for (_, piso) in pisos.iter() {
            citados.extend(piso.material);
        }
        for (_, forro) in forros.iter() {
            citados.extend(forro.material);
        }
        for (_, pilar) in pilares.iter() {
            citados.extend(pilar.material);
        }
        for (_, viga) in vigas.iter() {
            citados.extend(viga.material);
        }
        for (_, laje) in lajes.iter() {
            citados.extend(laje.material);
        }
        for (_, cobertura) in coberturas.iter() {
            citados.extend(cobertura.material);
        }
        for (_, chapa) in chapas.iter() {
            citados.insert(chapa.material);
            for (_, fita) in chapa.fitas.iter() {
                citados.extend(fita);
            }
            for usinagem in &chapa.usinagens {
                if let crate::usinagem::Usinagem::Recorte { fita, .. } = usinagem {
                    citados.extend(*fita);
                }
            }
        }
        for (_, movel) in moveis.iter() {
            citados.extend(movel.bancada.as_ref().map(|b| b.material));
            if let Some(receita) = &movel.receita {
                for trecho in &receita.trechos {
                    citados.insert(trecho.caixa.material_caixa);
                    citados.insert(trecho.caixa.material_fundo);
                    citados.insert(trecho.caixa.material_frente);
                    citados.extend(trecho.caixa.material_fita_caixa);
                    citados.extend(trecho.caixa.material_fita_frente);
                    for lado in crate::receita::LadoDoTamponamento::TODOS {
                        if let Some(tamp) = trecho.acabamentos.do_lado(lado) {
                            citados.extend(tamp.material);
                        }
                    }
                    for lado in crate::receita::LadoDoArremate::TODOS {
                        if let Some(arr) = trecho.acabamentos.arremate_do_lado(lado) {
                            citados.extend(arr.material);
                        }
                    }
                    materiais_do_vao(&trecho.interior, &mut citados);
                }
            }
            for ajuste in &movel.ajustes {
                match ajuste.mudanca {
                    crate::ajuste::Mudanca::Material(id) => {
                        citados.insert(id);
                    }
                    crate::ajuste::Mudanca::Fita { fita, .. } => {
                        citados.extend(fita);
                    }
                    _ => {}
                }
            }
        }
        // o material pintado no modelo livre (entrada `mat-projeto:` da geometria) também conta como citado
        for (_, objeto) in modelos_livres.iter() {
            citados.extend(objeto.geometria.materiais_do_projeto());
        }
        citados
    }
    pub fn itens_ferragem(self) -> &'a Tabela<ItemFerragem> {
        &self.dados.itens_ferragem
    }
    pub fn desenhos(self) -> &'a Tabela<Desenho2D> {
        &self.dados.desenhos
    }
    pub fn cenas(self) -> &'a Tabela<Cena> {
        &self.dados.cenas
    }
    pub fn etiquetas(self) -> &'a Tabela<Etiqueta> {
        &self.dados.etiquetas
    }
    pub fn recursos(self) -> &'a Tabela<Recurso> {
        &self.dados.recursos
    }
    pub fn avisos_aceitos(self) -> &'a Tabela<AvisoAceito> {
        &self.dados.avisos_aceitos
    }
    pub fn vistas(self) -> &'a Tabela<DefinicaoDeVista> {
        &self.dados.vistas
    }
    pub fn pranchas(self) -> &'a Tabela<Prancha> {
        &self.dados.pranchas
    }
    /// Os modelos livres do projeto.
    pub fn modelos_livres(self) -> &'a Tabela<ObjetoLivre> {
        &self.dados.modelos_livres
    }
    /// Os eletrodutos do projeto.
    pub fn eletrodutos(self) -> &'a Tabela<Eletroduto> {
        &self.dados.eletrodutos
    }
    /// As remessas do arquiteto.
    pub fn remessas(self) -> &'a Tabela<Remessa> {
        &self.dados.remessas
    }
    /// Os itens da conferência com a ponte.
    pub fn itens_da_ponte(self) -> &'a Tabela<ItemDaPonte> {
        &self.dados.itens_da_ponte
    }
    /// As justificativas da conferência.
    pub fn justificativas_da_ponte(self) -> &'a Tabela<JustificativaDaPonte> {
        &self.dados.justificativas_da_ponte
    }
    /// As aprovações do arquiteto.
    pub fn aprovacoes_da_ponte(self) -> &'a Tabela<AprovacaoDaPonte> {
        &self.dados.aprovacoes_da_ponte
    }

    /// O desenho livre da vista (o de dono [`DonoDesenho::Vista`](crate::DonoDesenho::Vista)),
    /// se já foi criado: só o que o usuário desenhou por cima da vista gerada.
    pub fn desenho_da_vista(
        self,
        vista: Id<DefinicaoDeVista>,
    ) -> Option<(Id<Desenho2D>, &'a Desenho2D)> {
        let dono = DonoDesenho::Vista { vista };
        self.dados.desenhos.iter().find(|(_, d)| d.dono == dono)
    }

    /// O desenho da prancha (o de dono [`DonoDesenho::Prancha`](crate::DonoDesenho::Prancha)),
    /// com a folha e as janelas, se já foi criado.
    pub fn desenho_da_prancha(
        self,
        prancha: Id<Prancha>,
    ) -> Option<(Id<Desenho2D>, &'a Desenho2D)> {
        let dono = DonoDesenho::Prancha { prancha };
        self.dados.desenhos.iter().find(|(_, d)| d.dono == dono)
    }

    /// As pranchas em ordem de número (o `n` de "folha n de N").
    pub fn pranchas_em_ordem(self) -> Vec<(Id<Prancha>, &'a Prancha)> {
        let mut v: Vec<_> = self.dados.pranchas.iter().collect();
        v.sort_by_key(|(id, p)| (p.numero, *id));
        v
    }

    /// O menor número de prancha maior que o de todas as pranchas (1 se não há nenhuma).
    pub fn proximo_numero_de_prancha(self) -> u32 {
        self.dados
            .pranchas
            .iter()
            .map(|(_, p)| p.numero)
            .max()
            .map_or(1, |m| m.saturating_add(1))
    }

    /// A tabela de um tipo, de forma genérica.
    pub fn tabela<T: Objeto>(self) -> &'a Tabela<T> {
        T::tabela(self.dados)
    }

    /// Um objeto de qualquer tabela pelo identificador.
    pub fn obter<T: Objeto>(self, id: Id<T>) -> Option<&'a T> {
        T::tabela(self.dados).obter(id)
    }

    /// Se o objeto existe, qualquer que seja a tabela.
    pub fn existe(self, objeto: IdQualquer) -> bool {
        self.dados.existe(objeto)
    }

    /// Chapas de um móvel, em ordem de identificador.
    pub fn chapas_do_movel(
        self,
        movel: Id<Movel>,
    ) -> impl Iterator<Item = (Id<Chapa>, &'a Chapa)> + use<'a> {
        self.dados
            .chapas
            .iter()
            .filter(move |(_, c)| c.movel == movel)
    }

    /// Ferragens de um móvel, em ordem de identificador.
    pub fn ferragens_do_movel(
        self,
        movel: Id<Movel>,
    ) -> impl Iterator<Item = (Id<FerragemAplicada>, &'a FerragemAplicada)> + use<'a> {
        self.dados
            .ferragens
            .iter()
            .filter(move |(_, f)| f.movel == movel)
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

/// Materiais de gaveteiros de um vão, recursivamente (vão dividido em partes).
fn materiais_do_vao(vao: &crate::receita::Vao, citados: &mut BTreeSet<Id<Material>>) {
    match &vao.conteudo {
        crate::receita::Conteudo::Livre(itens) => {
            for item in itens {
                if let crate::receita::Item::Gaveteiro { construcao, .. } = item {
                    citados.extend(construcao.material_caixa);
                    citados.extend(construcao.material_fundo);
                }
            }
        }
        crate::receita::Conteudo::Dividido { partes, .. } => {
            for parte in partes {
                materiais_do_vao(&parte.vao, citados);
            }
        }
    }
}
