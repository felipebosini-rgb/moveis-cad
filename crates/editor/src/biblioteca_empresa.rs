//! A biblioteca da empresa do lado do editor (PR 9): o que pode sair do projeto para a biblioteca, e a
//! medida que vai junto.
//!
//! - Só guarda objeto que **passou no exame**: objeto ou parte em quarentena é recusado com o motivo.
//! - A **medida sai da malha** (a caixa do modelo, como a decoração inserida a ocupa), não do que a pessoa
//!   digita. O GLB guardado é o do recurso do projeto (a versão limpa).
//! - Eletrodoméstico com receita guarda também a receita (como JSON), e ao inserir de volta ela gera o objeto
//!   editável ([`crate::Sessao::inserir_item_da_biblioteca`]).
//! - Quem insere de volta usa [`crate::Sessao::inserir_item_da_biblioteca`] (ou a inserção do GLB guardado),
//!   que roda o exame de novo.
//! - Guardar tem duas partes: [`crate::Sessao::preparar_guardar_objeto`] tira do projeto o GLB e a receita (na
//!   interface, rápido); [`PedidoDeGuardar::executar`] mede, pede a miniatura e grava (pode ir para a thread
//!   de trabalho, porque não toca no projeto).

use std::fmt;
use std::path::Path;

use acervo::{Apoio, Subcategoria};
use biblioteca::{ErroBiblioteca, ItemDaBiblioteca, Medida, NovoItem};
use importador::Formato;
use importador::recursos::SemRecursos;
use modelo::{
    Id, MontagemDaTorneira, ObjetoMalha, ObjetoParametrico, ParteDaMalha, TipoParametrico,
};

use crate::sessao::Sessao;

/// O que a pessoa informa ao guardar um objeto. A medida não entra aqui: sai da malha.
#[derive(Debug, Clone, PartialEq)]
pub struct DadosDoObjetoGuardado {
    pub nome: String,
    pub subcategoria: Subcategoria,
    pub apoio: Apoio,
    pub fonte: Option<String>,
    pub licenca: Option<String>,
}

/// Por que um objeto do projeto não foi guardado na biblioteca. O texto vai para a tela.
#[derive(Debug, Clone, PartialEq)]
pub enum ErroDeGuardar {
    /// O objeto não está mais no projeto.
    ObjetoAusente,
    /// O objeto (ou parte dele) está em quarentena: só se guarda o que passou no exame.
    Quarentena(String),
    /// O arquivo do objeto não está na memória (projeto ainda não carregado por inteiro, ou arquivo
    /// que falta).
    ArquivoAusente,
    /// O modelo não é um GLB ou tem arquivos externos, que a biblioteca não guarda ainda.
    FormatoNaoSuportado(String),
    /// Não deu para tirar a medida da malha (sem triângulos, GLB ilegível).
    Medida(String),
    /// O objeto tem partes escondidas (um lado que virou chapa, por exemplo). A biblioteca não guarda sem elas,
    /// e não pode devolvê-las.
    PartesOcultas,
    /// A biblioteca recusou ou não pôde gravar.
    Biblioteca(ErroBiblioteca),
}

impl fmt::Display for ErroDeGuardar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ObjetoAusente => write!(f, "o objeto não está mais no projeto"),
            Self::Quarentena(m) => write!(f, "não guardado: {m}"),
            Self::ArquivoAusente => write!(f, "o arquivo do objeto não está disponível"),
            Self::FormatoNaoSuportado(m) => write!(f, "não guardado: {m}"),
            Self::Medida(m) => write!(f, "não foi possível medir o objeto: {m}"),
            Self::PartesOcultas => write!(
                f,
                "não guardado: o objeto tem partes escondidas (um lado que virou chapa, por exemplo), e a biblioteca ainda não guarda objeto assim"
            ),
            Self::Biblioteca(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ErroDeGuardar {}

impl From<ErroBiblioteca> for ErroDeGuardar {
    fn from(e: ErroBiblioteca) -> Self {
        Self::Biblioteca(e)
    }
}

/// A medida de um GLB em mm (largura, profundidade, altura, eixo para cima): a caixa do modelo, a mesma que
/// a decoração inserida ocupa na cena. Sem triângulo, erro.
pub fn medida_do_glb(bytes: &[u8]) -> Result<Medida, String> {
    let cena = importador::ler_bytes(
        Formato::Glb,
        bytes,
        &SemRecursos,
        &importador::Opcoes::da_versao_limpa(),
    )
    .map_err(|e| format!("o GLB não foi lido ({e})"))?;
    let caixa = vista3d::caixa_da_decoracao(&cena);
    if caixa.e_vazia() {
        return Err("o modelo não tem triângulos".into());
    }
    let [x0, y0, z0] = caixa.min;
    let [x1, y1, z1] = caixa.max;
    Ok(Medida {
        largura: x1 - x0,
        profundidade: y1 - y0,
        altura: z1 - z0,
    })
}

/// O que sai do projeto para a biblioteca: o GLB e a receita já tirados do projeto, e o que a pessoa digitou.
/// Não toca no projeto e pode ir para outra thread (é `Send`): a medida, a miniatura e a gravação ficam em
/// [`PedidoDeGuardar::executar`].
#[derive(Debug, Clone, PartialEq)]
pub struct PedidoDeGuardar {
    glb: Vec<u8>,
    receita: Option<serde_json::Value>,
    credito: Option<serde_json::Value>,
    dados: DadosDoObjetoGuardado,
    /// Fonte e licença que vêm do crédito do objeto. Quando o crédito traz um deles, esse vale sobre o que a pessoa
    /// digitou: a regra mora aqui, no pedido, para todo caminho que chega a gravar (D1). Campo vazio no crédito não
    /// trava nada: o que estiver digitado (ou o do item, pela tela) vale (D3).
    do_credito: DoCredito,
}

/// A fonte e a licença que o crédito do objeto põe no item (só os campos que o crédito traz preenchidos).
#[derive(Debug, Clone, Default, PartialEq)]
struct DoCredito {
    fonte: Option<String>,
    licenca: Option<String>,
}

impl DoCredito {
    /// O crédito do objeto `id`: cada campo entra só se tem texto (sem espaço nas pontas).
    fn de(credito: Option<&modelo::CreditoDoObjeto>) -> Self {
        let texto = |t: &str| Some(t.trim().to_owned()).filter(|t| !t.is_empty());
        match credito {
            Some(c) => Self {
                fonte: texto(&c.fonte),
                licenca: texto(&c.licenca),
            },
            None => Self::default(),
        }
    }

    /// Os dados com a fonte e a licença do crédito no lugar das digitadas, onde o crédito tem texto.
    fn aplicar(&self, mut dados: DadosDoObjetoGuardado) -> DadosDoObjetoGuardado {
        if let Some(fonte) = &self.fonte {
            dados.fonte = Some(fonte.clone());
        }
        if let Some(licenca) = &self.licenca {
            dados.licenca = Some(licenca.clone());
        }
        dados
    }
}

impl PedidoDeGuardar {
    /// O GLB que vai para a biblioteca (a versão limpa do recurso do projeto).
    pub fn glb(&self) -> &[u8] {
        &self.glb
    }

    /// O mesmo pedido com o que a pessoa digitou no diálogo (o pedido é preparado ao abrir, antes de saber o
    /// nome; ao guardar, recebe os dados certos). Com crédito, a fonte e a licença do crédito continuam mandando
    /// sobre o digitado (D1), mesmo que o diálogo mande outra coisa.
    pub fn com_dados(mut self, dados: DadosDoObjetoGuardado) -> Self {
        self.dados = self.do_credito.aplicar(dados);
        self
    }

    /// Mede o modelo (a caixa da malha), pede a miniatura a `miniatura` (que pode devolver `None`: sem GPU, por
    /// exemplo, e aí o item fica sem miniatura) e grava o item em `raiz`. Não toca no projeto.
    pub fn executar(
        self,
        raiz: &Path,
        miniatura: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<ItemDaBiblioteca, ErroDeGuardar> {
        let medida = medida_do_glb(&self.glb).map_err(ErroDeGuardar::Medida)?;
        let imagem = miniatura(&self.glb);
        let novo = NovoItem {
            nome: self.dados.nome,
            subcategoria: self.dados.subcategoria,
            apoio: self.dados.apoio,
            medida_mm: medida,
            fonte: self.dados.fonte,
            licenca: self.dados.licenca,
            receita: self.receita,
            credito: self.credito,
        };
        Ok(biblioteca::guardar(
            raiz,
            &novo,
            &self.glb,
            imagem.as_deref(),
        )?)
    }
}

/// O crédito que um item da biblioteca leva, lido com os filtros do projeto (`modelo::credito_de_valor`). `None`
/// quando o item não tem crédito, ou quando o que está gravado não é um crédito válido.
pub fn credito_do_item(item: &ItemDaBiblioteca) -> Option<modelo::CreditoDoObjeto> {
    item.credito.as_ref().and_then(modelo::credito_de_valor)
}

/// Recusa de guardar um objeto com partes ocultas. Sem partes, `None`.
pub fn recusa_por_partes_ocultas(partes_ocultas: &[ParteDaMalha]) -> Option<ErroDeGuardar> {
    (!partes_ocultas.is_empty()).then_some(ErroDeGuardar::PartesOcultas)
}

/// Tolerância, em mm, entre a medida guardada e a da receita (a mesma caixa, gerada de novo).
const TOLERANCIA_DA_RECEITA_MM: f64 = 1.0;

/// O nome do arquivo que a inserção dá ao GLB de um item da biblioteca: leva o código do item, para que, guardado
/// de novo, o objeto ache de onde veio (crédito e apoio). O código é de letras, números e traço: não vira caminho.
pub fn arquivo_do_item(id: &str) -> String {
    format!("{PREFIXO_DO_ARQUIVO}{id}.glb")
}

/// O código do item da biblioteca que um nome de arquivo do projeto traz (o de [`arquivo_do_item`]). `None` para
/// qualquer outro nome, inclusive o do GLB que entrou sem item.
pub fn id_do_item_pelo_arquivo(nome_do_arquivo: &str) -> Option<&str> {
    nome_do_arquivo
        .strip_prefix(PREFIXO_DO_ARQUIVO)?
        .strip_suffix(".glb")
        .filter(|id| !id.is_empty())
}

/// O nome do arquivo de um GLB que entra sem item (inserção direta, sem origem na biblioteca).
pub const ARQUIVO_SEM_ITEM: &str = "objeto-da-biblioteca.glb";

const PREFIXO_DO_ARQUIVO: &str = "biblioteca-da-empresa-";

/// Como um item da biblioteca entra no projeto. Com receita que confere, é o eletrodoméstico editável. Sem receita,
/// ou com receita que não serve (não é válida, ou não gera a medida guardada), entra o GLB guardado como decoração,
/// com o aviso do que não bateu (N9).
#[derive(Debug, Clone, PartialEq)]
pub enum Entrada {
    Receita(ObjetoParametrico),
    Decoracao { aviso: Option<String> },
}

/// Decide como o item entra (ver [`Entrada`]).
pub fn entrada_da_biblioteca(item: &ItemDaBiblioteca) -> Entrada {
    // Com crédito, entra como o GLB guardado: o eletrodoméstico gerado por receita não leva crédito, e o crédito é
    // o que a licença pede manter. Guardar grava os dois quando o objeto tem os dois; na inserção o crédito vence.
    if item.receita.is_none() || credito_do_item(item).is_some() {
        return Entrada::Decoracao { aviso: None };
    }
    match receita_para_inserir(item) {
        Ok(receita) => Entrada::Receita(receita),
        // Aviso curto (Q2): a mensagem da inserção e o aviso juntos têm de caber numa linha da barra (820 px). O motivo
        // técnico (receita inválida ou com outra medida) não vai para a tela.
        Err(_motivo) => Entrada::Decoracao {
            aviso: Some(AVISO_RECEITA_NAO_CONFERE.to_owned()),
        },
    }
}

/// O aviso quando a receita do item não serve e o modelo guardado entra como decoração (Q2).
pub const AVISO_RECEITA_NAO_CONFERE: &str = "Receita não confere: entrou como decoração.";

/// A receita do item, pronta para inserir: é válida e gera a mesma medida que foi guardada. Receita trocada
/// (uma coifa no lugar de um fogão) não insere um objeto errado.
pub fn receita_para_inserir(item: &ItemDaBiblioteca) -> Result<ObjetoParametrico, String> {
    let receita = receita_da_biblioteca(item.receita.as_ref())
        .ok_or_else(|| "a receita do item não é válida".to_owned())?;
    let glb = objetos::gerar_glb(&receita).map_err(|e| e.to_string())?;
    let medida = medida_do_glb(&glb)?;
    let bate = [
        (medida.largura, item.medida_mm.largura),
        (medida.profundidade, item.medida_mm.profundidade),
        (medida.altura, item.medida_mm.altura),
    ]
    .iter()
    .all(|(gerada, guardada)| (gerada - guardada).abs() <= TOLERANCIA_DA_RECEITA_MM);
    if bate {
        Ok(receita)
    } else {
        Err("a receita não bate com o objeto guardado (outra medida)".into())
    }
}

/// O apoio com que um objeto da receita começa na tela de guardar. `None`: a receita não diz onde o objeto se apoia
/// (decoração sem receita, forno e televisor com pé, que não estão no chão), e a tela mostra Chão editável, com o aviso
/// de que não deu para saber.
pub fn apoio_inicial(receita: Option<&ObjetoParametrico>) -> Option<Apoio> {
    let tipo = &receita?.tipo;
    // Sem `_`: cada variante por código tem o apoio dela escrito aqui (N4/N10). Variante nova não compila até
    // ganhar o seu apoio, e a tabela de testes confere todas.
    match tipo {
        TipoParametrico::Coifa { ilha: true } => Some(Apoio::Teto),
        TipoParametrico::Coifa { ilha: false } => Some(Apoio::Parede),
        TipoParametrico::ArCondicionado => Some(Apoio::Parede),
        TipoParametrico::Televisor { com_pe: false } => Some(Apoio::Parede),
        // Base a 500 mm (televisor com pé): nem chão nem bancada, então sem palpite.
        TipoParametrico::Televisor { com_pe: true } => None,
        // Base a 800 mm (forno): nem chão nem bancada, então sem palpite.
        TipoParametrico::Forno => None,
        TipoParametrico::Cooktop { .. } | TipoParametrico::MicroOndas => Some(Apoio::Bancada),
        TipoParametrico::CubaDeBanheiro { .. } | TipoParametrico::PiaDeCozinha { .. } => {
            Some(Apoio::Bancada)
        }
        // Suspenso: a bacia é presa à parede (N10/T2).
        TipoParametrico::Lavatorio { com_coluna: false } => Some(Apoio::Parede),
        TipoParametrico::Lavatorio { com_coluna: true } => Some(Apoio::Chao),
        TipoParametrico::Tanque { com_coluna: false } => Some(Apoio::Parede),
        TipoParametrico::Tanque { com_coluna: true } => Some(Apoio::Chao),
        TipoParametrico::Torneira { montagem } => match montagem {
            MontagemDaTorneira::BancadaBaixa | MontagemDaTorneira::BancadaAlta => {
                Some(Apoio::Bancada)
            }
            MontagemDaTorneira::Parede => Some(Apoio::Parede),
        },
        TipoParametrico::Chuveiro { de_parede: true } => Some(Apoio::Parede),
        TipoParametrico::Chuveiro { de_parede: false } => Some(Apoio::Teto),
        TipoParametrico::Geladeira { .. }
        | TipoParametrico::Fogao { .. }
        | TipoParametrico::LavaLoucas
        | TipoParametrico::Lavadora { .. }
        | TipoParametrico::Secadora
        | TipoParametrico::Bacia { .. }
        | TipoParametrico::BoxDeVidro { .. }
        | TipoParametrico::Banheira { .. } => Some(Apoio::Chao),
    }
}

/// A receita de um item da biblioteca, lida de volta. `None` se não há receita ou se ela não é uma receita
/// válida (aí o item entra como decoração comum, com o GLB guardado).
pub fn receita_da_biblioteca(receita: Option<&serde_json::Value>) -> Option<ObjetoParametrico> {
    let valor = receita?.clone();
    let lida: ObjetoParametrico = serde_json::from_value(valor).ok()?;
    lida.e_valida().then_some(lida)
}

/// O que a biblioteca leva de um objeto do projeto: o GLB emprestado do projeto, e a receita e o crédito como JSON.
struct FonteParaGuardar<'a> {
    glb: &'a [u8],
    receita: Option<serde_json::Value>,
    credito: Option<serde_json::Value>,
}

impl Sessao {
    /// O GLB e a receita do objeto `id` para a biblioteca, depois do exame: quarentena (o objeto ou uma parte),
    /// formato (só GLB) e arquivos externos são recusados com o motivo. Sem copiar nada.
    fn fonte_para_guardar(
        &self,
        id: Id<ObjetoMalha>,
    ) -> Result<FonteParaGuardar<'_>, ErroDeGuardar> {
        let projeto = self.projeto();
        let objeto = projeto.obter(id).ok_or(ErroDeGuardar::ObjetoAusente)?;
        if objeto.em_quarentena() {
            return Err(ErroDeGuardar::Quarentena(
                "o objeto está em quarentena e só entra na biblioteca depois do exame".into(),
            ));
        }
        if !objeto.partes_em_quarentena.is_empty() {
            return Err(ErroDeGuardar::Quarentena(
                "uma parte do objeto está em quarentena".into(),
            ));
        }
        if let Some(recusa) = recusa_por_partes_ocultas(&objeto.partes_ocultas) {
            return Err(recusa);
        }
        let recurso = projeto
            .recursos()
            .obter(objeto.recurso)
            .ok_or(ErroDeGuardar::ArquivoAusente)?;
        if recurso.extensao != "glb" {
            return Err(ErroDeGuardar::FormatoNaoSuportado(format!(
                "só GLB entra na biblioteca (este é .{})",
                recurso.extensao
            )));
        }
        let arquivos = self
            .arquivos_dos_recursos()
            .get(&recurso.hash)
            .ok_or(ErroDeGuardar::ArquivoAusente)?;
        if !arquivos.externos.is_empty() {
            return Err(ErroDeGuardar::FormatoNaoSuportado(
                "o modelo tem arquivos externos (a biblioteca guarda só o GLB)".into(),
            ));
        }
        let receita = match &objeto.parametrico {
            Some(p) => {
                Some(serde_json::to_value(p).map_err(|e| ErroBiblioteca::Gravacao(e.to_string()))?)
            }
            None => None,
        };
        // O crédito vai inteiro, como o projeto o tem: o que veio incompleto segue incompleto.
        let credito = match &objeto.credito {
            Some(c) => {
                Some(serde_json::to_value(c).map_err(|e| ErroBiblioteca::Gravacao(e.to_string()))?)
            }
            None => None,
        };
        Ok(FonteParaGuardar {
            glb: &arquivos.principal[..],
            receita,
            credito,
        })
    }

    /// Confere, sem copiar nada, se o objeto `id` pode ir para a biblioteca. A tela usa isto ao abrir o diálogo
    /// (o botão Guardar fica desligado com o motivo).
    pub fn pode_guardar_objeto(&self, id: Id<ObjetoMalha>) -> Result<(), ErroDeGuardar> {
        self.fonte_para_guardar(id).map(|_| ())
    }

    /// Tira do projeto o que a biblioteca precisa (GLB e receita) e o junta ao que a pessoa digitou. Recusa como
    /// [`Sessao::pode_guardar_objeto`]. O resultado não depende mais do projeto: pode ir para outra thread.
    pub fn preparar_guardar_objeto(
        &self,
        id: Id<ObjetoMalha>,
        dados: &DadosDoObjetoGuardado,
    ) -> Result<PedidoDeGuardar, ErroDeGuardar> {
        let fonte = self.fonte_para_guardar(id)?;
        // Com crédito, a fonte e a licença do item são as do crédito: o que a pessoa digitou não o contradiz (M2).
        let do_credito = DoCredito::de(self.projeto().obter(id).and_then(|m| m.credito.as_ref()));
        Ok(PedidoDeGuardar {
            glb: fonte.glb.to_vec(),
            receita: fonte.receita,
            credito: fonte.credito,
            dados: do_credito.aplicar(dados.clone()),
            do_credito,
        })
    }

    /// Guarda na biblioteca da empresa o objeto `id` do projeto, em `raiz` (a pasta da biblioteca), sem miniatura.
    ///
    /// Recusa o que está em quarentena (o objeto inteiro ou alguma parte), o que não é GLB e o que não
    /// tem o arquivo em memória. A medida sai da malha. Não muda o projeto.
    pub fn guardar_objeto_na_biblioteca(
        &self,
        id: Id<ObjetoMalha>,
        raiz: &Path,
        dados: &DadosDoObjetoGuardado,
    ) -> Result<ItemDaBiblioteca, ErroDeGuardar> {
        self.preparar_guardar_objeto(id, dados)?
            .executar(raiz, |_| None)
    }

    /// Insere da biblioteca o item já lido e conferido (`glb` é o arquivo que [`biblioteca::ler_glb`] devolveu).
    /// Com receita que confere, o objeto volta **editável**: é o eletrodoméstico gerado pela receita (o nome automático
    /// dele, como ao inserir um eletrodoméstico do catálogo). Sem receita, ou com receita que não confere, é a
    /// decoração com o GLB guardado e o nome do item; o aviso de por que a receita não entrou vai para a mensagem.
    pub fn inserir_item_da_biblioteca(
        &mut self,
        item: &ItemDaBiblioteca,
        glb: &[u8],
        posicao: Option<modelo::PontoPlanta>,
    ) -> Result<Id<ObjetoMalha>, crate::ErroImportar> {
        match entrada_da_biblioteca(item) {
            Entrada::Receita(receita) => self.inserir_objeto_parametrico_com_nome(
                receita,
                &item.nome,
                &arquivo_do_item(&item.id),
                posicao,
            ),
            Entrada::Decoracao { aviso } => {
                let arquivo = arquivo_do_item(&item.id);
                let id = self.inserir_objeto_da_biblioteca_do_arquivo(
                    glb,
                    &item.nome,
                    &arquivo,
                    credito_do_item(item),
                    posicao,
                )?;
                if let Some(aviso) = aviso {
                    // O aviso começa frase: a mensagem da inserção termina e o aviso entra depois de um ponto (T4).
                    let mensagem = format!("{}. {aviso}", self.mensagem().trim_end_matches('.'));
                    self.definir_mensagem(mensagem);
                }
                Ok(id)
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn objeto_sem_partes_ocultas_passa_e_com_uma_parte_e_recusado() {
        assert!(recusa_por_partes_ocultas(&[]).is_none());
        let uma = [ParteDaMalha { no: 0, corpo: None }];
        assert_eq!(
            recusa_por_partes_ocultas(&uma),
            Some(ErroDeGuardar::PartesOcultas)
        );
        let texto = ErroDeGuardar::PartesOcultas.to_string();
        assert!(texto.contains("escondidas"), "{texto}");
    }
}
