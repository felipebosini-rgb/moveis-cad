//! Cópias do catálogo da empresa dentro do projeto: materiais e itens de ferragem.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::id::Id;
use crate::malha::Recurso;
use crate::medida::Medida;
use crate::receita::Sobreposicao;

/// Material copiado do catálogo (chapa, fita ou outro). O projeto guarda a cópia com a
/// revisão: mudar o catálogo não altera projeto antigo. Preço não mora no projeto.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub nome: String,
    /// Código no catálogo da empresa (chave da planilha).
    pub codigo: String,
    /// Revisão do item no catálogo quando foi copiado.
    pub revisao: u32,
    /// Códigos do material em sistemas externos (orçamento, estoque, ERP), por nome do
    /// sistema: por exemplo `{"marcenaria_app": "MA-123"}`. Ver [`Meta::codigos_externos`](crate::Meta::codigos_externos).
    pub codigos_externos: BTreeMap<String, String>,
    pub tipo: TipoMaterial,
    /// Cor RGB para a vista, quando não há textura.
    pub cor: Option<[u8; 3]>,
    /// Foto da cor do material (PNG, JPG ou JPEG) guardada como recurso do projeto. É a imagem de
    /// **cor** do material, seja de uma chapa do catálogo ou de um item do acervo; relevo e
    /// rugosidade ficam em [`AparenciaMaterial::mapas`].
    pub textura: Option<Id<Recurso>>,
    /// Aparência para o render realista (padrão gerado pelo programa, rugosidade, metal,
    /// transparência, de onde veio o item do acervo e os mapas de relevo e rugosidade). **Opcional
    /// e compatível**: arquivos antigos não têm o campo (vira `None`) e um material sem aparência
    /// não grava nada, então o arquivo regravado é o mesmo de antes.
    /// Um programa **anterior** a este campo ignora a chave ao abrir (campos desconhecidos são
    /// ignorados) e, portanto, a descarta ao regravar: a versão do formato não muda. Ver
    /// [`AparenciaMaterial`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aparencia: Option<AparenciaMaterial>,
}

/// Como o material aparece no render realista (modo Realista da vista 3D). Tudo é opcional: o que
/// faltar usa o padrão do tipo do material (ver a regra no `vista3d`).
///
/// **Precedência da textura**: a foto do catálogo (`Material::textura`) vale sobre o `padrao`
/// gerado; sem nenhuma das duas, vale uma regra pelo nome do material, e sem ela, só a cor.
///
/// Os campos `acervo` e `mapas` também entram no formato sem mudar a versão do `.axarq`: arquivo
/// antigo não os tem, e um programa anterior os descarta ao regravar (a mesma regra de `aparencia`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AparenciaMaterial {
    /// De onde veio a aparência, quando é um item do acervo (crédito e "há versão nova").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acervo: Option<OrigemAcervo>,
    /// Mapas de relevo (normal map OpenGL) e rugosidade, como recursos do projeto. A imagem de cor
    /// continua em `Material::textura`. Guardados desde já; o render ainda não os usa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mapas: Option<MapasMaterial>,
    /// Padrão gerado por código (madeira, pedra, azulejo...), sem arquivo de imagem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padrao: Option<PadraoMaterial>,
    /// Tamanho físico, em mm (ao longo do veio × transversal), que a textura cobre antes de se
    /// repetir. Sem ele: a chapa inteira para a foto de uma chapa; o padrão tem o seu próprio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tamanho_mm: Option<[f64; 2]>,
    /// 0 = espelho, 1 = fosco. Sem valor: o padrão do tipo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rugosidade: Option<f64>,
    /// 0 = dielétrico, 1 = metal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metalico: Option<f64>,
    /// 0 = opaco, 1 = totalmente transparente (vidro).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transparencia: Option<f64>,
    /// 0 = só o reflexo do ambiente, 1 = espelho.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reflexo: Option<f64>,
}

/// Origem de uma aparência que veio do acervo CC0/Apache-2.0 (ver o `acervo`): o id do item, a
/// revisão que foi copiada e a licença. O projeto guarda isso para dar o crédito e avisar quando
/// há uma revisão nova do item no acervo instalado. Não é editável como aparência própria.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrigemAcervo {
    /// `fonte/codigo`, por exemplo `ambientcg/Wood049`.
    pub id: String,
    /// Revisão do item no acervo quando foi copiado (1 ou mais).
    pub revisao: u32,
    /// Código SPDX da licença: `CC0-1.0` ou `Apache-2.0`.
    pub licenca: String,
}

/// Mapas de um material como recursos do projeto (cada um é um recurso de imagem PNG, JPG ou JPEG).
/// Os dois são opcionais. A imagem de cor não mora aqui, mas em `Material::textura`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MapasMaterial {
    /// Mapa de relevo: normal map em convenção OpenGL (eixo Y para cima).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relevo: Option<Id<Recurso>>,
    /// Mapa de rugosidade (tons de cinza).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rugosidade: Option<Id<Recurso>>,
}

/// Padrão de textura **gerado pelo programa** (sem baixar nada nem pesar no instalador), com os
/// parâmetros que o usuário pode ajustar. O gerador (determinístico, com semente) fica no
/// `vista3d`. O veio da madeira corre ao longo do lado `comprimento` da chapa (ver [`Veio`](crate::Veio)).
///
/// Formato no JSON, como nos demais enums do modelo: objeto com a etiqueta `tipo` e os campos ao
/// lado (`{"tipo": "madeira", "cor_clara": [..], "espacamento_mm": 6.0}`); medidas em mm são `f64`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum PadraoMaterial {
    /// Madeira com veio contínuo, nós e variação de tom.
    Madeira {
        cor_clara: [u8; 3],
        cor_escura: [u8; 3],
        /// Distância média entre os veios, em mm.
        espacamento_mm: f64,
        #[serde(default)]
        semente: u32,
    },
    /// Pedra polida (granito, quartzo): grãos claros e escuros.
    Pedra {
        cor_base: [u8; 3],
        cor_clara: [u8; 3],
        cor_escura: [u8; 3],
        /// Tamanho médio do grão, em mm.
        grao_mm: f64,
        #[serde(default)]
        semente: u32,
    },
    /// Azulejo ou porcelanato com rejunte: o tamanho da peça e do rejunte em mm.
    Azulejo {
        cor_peca: [u8; 3],
        cor_rejunte: [u8; 3],
        peca_mm: [f64; 2],
        rejunte_mm: f64,
        #[serde(default)]
        semente: u32,
    },
    /// Piso liso com manchas leves e junta fina.
    Piso {
        cor: [u8; 3],
        cor_junta: [u8; 3],
        peca_mm: [f64; 2],
        junta_mm: f64,
        #[serde(default)]
        semente: u32,
    },
    /// Concreto ou cimento queimado.
    Concreto {
        cor: [u8; 3],
        #[serde(default)]
        semente: u32,
    },
    /// Metal escovado (inox, alumínio): riscos finos ao longo do veio.
    MetalEscovado {
        cor: [u8; 3],
        #[serde(default)]
        semente: u32,
    },
    /// Laminado liso com micro-ruído.
    Laminado {
        cor: [u8; 3],
        #[serde(default)]
        semente: u32,
    },
}

/// Tipo do material e as medidas que dependem dele.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum TipoMaterial {
    /// Chapa: espessura e tamanho da chapa inteira; refilo perdido em cada borda.
    ///
    /// **O veio da chapa corre ao longo do `comprimento`** (a convenção do `CH001` e do plano de
    /// corte): cadastre a chapa do fornecedor com o lado do veio em `comprimento`. Chapa com veio
    /// e `comprimento < largura` provoca o aviso `FB015` (medidas provavelmente trocadas).
    Chapa {
        espessura: Medida,
        comprimento: Medida,
        largura: Medida,
        tem_veio: bool,
        refilo: Medida,
    },
    /// Fita de borda; `combina_com` é o código da chapa com que combina.
    Fita {
        largura: Medida,
        espessura: Medida,
        combina_com: Option<String>,
    },
    Outro,
}

/// Código da chapa provisória "A definir" da caixa e da frente: o material ainda não foi escolhido.
pub const CODIGO_A_DEFINIR: &str = "axiordos:a-definir";
/// Código da chapa provisória "A definir" do fundo.
pub const CODIGO_A_DEFINIR_FUNDO: &str = "axiordos:a-definir-fundo";
/// Código da chapa provisória que nasce ao virar chapa uma peça do desenho livre sem par no catálogo. Vários materiais
/// podem ter este código: um por material de origem, espessura e veio.
pub const CODIGO_A_DEFINIR_DESENHO: &str = "axiordos:a-definir-desenho";

impl Material {
    /// Espessura da chapa ou da fita.
    pub const fn espessura(&self) -> Option<Medida> {
        match &self.tipo {
            TipoMaterial::Chapa { espessura, .. } | TipoMaterial::Fita { espessura, .. } => {
                Some(*espessura)
            }
            TipoMaterial::Outro => None,
        }
    }

    pub const fn e_chapa(&self) -> bool {
        matches!(self.tipo, TipoMaterial::Chapa { .. })
    }

    pub const fn e_fita(&self) -> bool {
        matches!(self.tipo, TipoMaterial::Fita { .. })
    }

    /// Se é um material provisório "A definir" (a chapa da caixa, da frente, do fundo ou do desenho livre cujo
    /// material ainda não foi escolhido). Enquanto uma chapa o usar, trava o pedido de corte (`FB026`). A marca é o
    /// código, comparado exatamente: nenhum campo novo no arquivo, então `VERSAO_FORMATO` não muda.
    pub fn a_definir(&self) -> bool {
        self.codigo == CODIGO_A_DEFINIR
            || self.codigo == CODIGO_A_DEFINIR_FUNDO
            || self.codigo == CODIGO_A_DEFINIR_DESENHO
    }
}

/// Item de ferragem copiado do catálogo, com a sua regra de furação.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemFerragem {
    pub nome: String,
    pub codigo: String,
    pub revisao: u32,
    /// Tipo como vem da planilha (texto livre, por exemplo "dobradiça").
    pub tipo: String,
    /// Unidade de compra (por exemplo "un", "par").
    pub unidade: String,
    /// Quantas ferragens aplicadas (uma por lado, por furo...) formam **um kit indivisível**
    /// vendido junto: 2 para a corrediça comprada em "par" com uma aplicada por lado da gaveta;
    /// 1 (o padrão) quando se compra uma a uma.
    ///
    /// **Não é para pacote ou caixa de venda** (por exemplo "cavilha, pacote de 100"): isso é
    /// preço por unidade e embalagem, assunto do orçamento no Marcenaria App, que cadastra a
    /// cavilha a preço unitário. Por isso a lista de compras arredonda **por ambiente**,
    /// `ceil(aplicadas / pecas_por_unidade)`: um kit não se divide entre ambientes, e cada
    /// ambiente leva os seus pares inteiros.
    ///
    /// Ausente no JSON vale 1, e 1 não é gravado (arquivos antigos abrem iguais). A validação
    /// do modelo recusa zero ([`Erro::PecasPorUnidadeZero`](crate::Erro::PecasPorUnidadeZero)).
    #[serde(
        default = "um_por_unidade",
        skip_serializing_if = "ItemFerragem::e_um_por_unidade"
    )]
    pub pecas_por_unidade: u32,
    /// Códigos do item em sistemas externos, por nome do sistema. Ver
    /// [`Meta::codigos_externos`](crate::Meta::codigos_externos).
    pub codigos_externos: BTreeMap<String, String>,
    pub regra: RegraFuracao,
    /// Quando e por quem a regra de furação foi conferida com a ficha técnica do fabricante.
    /// `None` = não conferida: a exportação de usinagem (DXF, furação na etiqueta) é bloqueada
    /// pela verificação `FB009` do pacote `fabricacao`. **Mudar qualquer medida da regra apaga
    /// a conferência** (ver [`ItemFerragem::sem_conferencia_se_regra_mudou`]; a transação faz
    /// isso sozinha). Ausente no JSON vale `None`, e `None` não é gravado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conferido_em: Option<Conferencia>,
    /// Medidas de forma do item, só para o desenho 3D (ver [`FormaFerragem`]). Nunca entram na
    /// furação. Ausente no JSON (e não gravada quando vazia), para que arquivo antigo abra e
    /// regrave igual.
    #[serde(default, skip_serializing_if = "FormaFerragem::e_vazia")]
    pub forma: FormaFerragem,
}

/// Conferência da regra de furação de um item de ferragem com a ficha técnica.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Conferencia {
    /// Data da conferência, no formato `AAAA-MM-DD`.
    pub data: String,
    /// Quem conferiu (nome livre).
    pub por: String,
}

/// Medidas de forma de um item de ferragem: só para o desenho 3D. Nunca entram na furação, e
/// mudar uma delas NÃO apaga a conferência da regra.
///
/// Cada campo é opcional; o desenho usa um valor padrão quando ele falta (ver o módulo
/// `forma3d` do pacote `chapas`). Quem usa o campo de cada tipo de item:
///
/// - puxador: `perfil`, `comprimento`, `secao`, `afastamento`;
/// - dobradiça de caneco: `comprimento_braco` (quanto o braço corre na lateral);
/// - corrediça telescópica: `altura` (altura do perfil) e `espessura`;
/// - trilho: `largura` (profundidade que o perfil ocupa) e `altura`;
/// - pistão: `diametro` (diâmetro do corpo).
///
/// Campos de outro tipo de item são guardados mas ignorados pelo desenho. Medida presente tem
/// de ser maior que zero (a validação do modelo recusa o resto).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FormaFerragem {
    /// Puxador: o perfil (barra, alça, concha ou botão).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perfil: Option<PerfilPuxador>,
    /// Puxador: comprimento total da peça.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comprimento: Option<Medida>,
    /// Puxador: diâmetro (ou lado) da barra.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secao: Option<Medida>,
    /// Puxador: distância da face da frente até a barra.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub afastamento: Option<Medida>,
    /// Dobradiça de caneco: quanto o braço corre na lateral, medido a partir da face interna da
    /// porta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comprimento_braco: Option<Medida>,
    /// Corrediça: altura do perfil.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub altura: Option<Medida>,
    /// Corrediça: espessura do perfil.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub espessura: Option<Medida>,
    /// Trilho: largura do perfil (no sentido da profundidade do vão). Padrão: a `largura` da regra.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub largura: Option<Medida>,
    /// Pistão: diâmetro do corpo (o raio do desenho é a metade). Padrão: 18 mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diametro: Option<Medida>,
}

/// Perfil de um puxador, para o desenho 3D. Na planilha e no JSON, em minúsculas
/// (`barra`, `alca`, `concha`, `botao`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerfilPuxador {
    /// Barra cilíndrica sobre dois pés (o mais comum, com dois furos).
    Barra,
    /// Alça: barra como a de barra, com as pontas encostadas nos pés.
    Alca,
    /// Concha: caixa rasa sobre a face.
    Concha,
    /// Botão: um pé e um disco (um furo).
    Botao,
}

impl FormaFerragem {
    /// Verdadeira quando nenhum campo de forma está preenchido.
    pub const fn e_vazia(&self) -> bool {
        self.perfil.is_none()
            && self.comprimento.is_none()
            && self.secao.is_none()
            && self.afastamento.is_none()
            && self.comprimento_braco.is_none()
            && self.altura.is_none()
            && self.espessura.is_none()
            && self.largura.is_none()
            && self.diametro.is_none()
    }
}

fn um_por_unidade() -> u32 {
    1
}

impl ItemFerragem {
    fn e_um_por_unidade(n: &u32) -> bool {
        *n == 1
    }

    /// Apaga a conferência se a regra de furação é diferente da de `anterior` e a conferência
    /// não foi renovada (continua igual à de `anterior`): quem muda uma medida precisa
    /// conferir de novo. Devolve se apagou. Conferência nova, posta junto com a regra
    /// nova, é respeitada. A transação chama esta função para todo item alterado pela pessoa; ao
    /// reaplicar um registro (desfazer, refazer, recuperação), não.
    pub fn sem_conferencia_se_regra_mudou(&mut self, anterior: &ItemFerragem) -> bool {
        if self.conferido_em.is_some()
            && self.conferido_em == anterior.conferido_em
            && self.regra != anterior.regra
        {
            self.conferido_em = None;
            return true;
        }
        false
    }
}

/// Uma faixa de uma tabela de quantidade: até `ate` (inclusive), `quantidade`; `ate = None`
/// vale para qualquer medida acima das faixas anteriores.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FaixaQuantidade {
    pub ate: Option<Medida>,
    pub quantidade: u8,
}

/// Tabela de quantidade por medida. A validação exige pelo menos uma faixa, limites em
/// ordem estritamente crescente e a última faixa aberta (`ate = None`), para que toda medida
/// tenha quantidade.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TabelaQuantidade(pub Vec<FaixaQuantidade>);

impl TabelaQuantidade {
    /// Quantidade para a medida: a da primeira faixa cujo limite não é menor que a medida.
    /// `None` se nenhuma faixa servir.
    pub fn quantidade_para(&self, medida: Medida) -> Option<u8> {
        self.0
            .iter()
            .find(|f| f.ate.is_none_or(|ate| medida <= ate))
            .map(|f| f.quantidade)
    }
}

/// Profundidade do tambor do minifix para chapas a partir de uma espessura.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProfundidadeTambor {
    pub espessura_minima: Medida,
    pub profundidade: Medida,
}

/// Regra de furação de um item de ferragem: **dado, não código**. Cada variante é um modelo
/// de regra do programa; os campos são as medidas que variam por marca. Trocar de marca é
/// trocar números na planilha. O rasgo de fundo não é ferragem: sai do
/// [`PadraoConstrutivo`](crate::PadraoConstrutivo).
///
/// No JSON a variante vai no campo `modelo`, ao lado das medidas:
/// `{"modelo": "minifix", "diametro_tambor": 15.0, ...}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "modelo", rename_all = "snake_case")]
pub enum RegraFuracao {
    Minifix(RegraMinifix),
    Cavilha(RegraCavilha),
    ParafusoMontagem(RegraParafusoMontagem),
    DobradicaCaneco(RegraDobradicaCaneco),
    CorredicaTelescopica(RegraCorredicaTelescopica),
    SuportePrateleira(RegraSuportePrateleira),
    Puxador(RegraPuxador),
    Pistao(RegraPistao),
    /// Trilho (superior e inferior) da porta de correr: ver [`RegraTrilho`].
    Trilho(RegraTrilho),
    /// Dobradiça de ligação entre as folhas da porta de canto: ver [`RegraDobradicaDeLigacao`].
    DobradicaDeLigacao(RegraDobradicaDeLigacao),
    /// Ferragem de canto (carrossel, meia-lua ou canto mágico): ver [`RegraFerragemDeCanto`].
    FerragemDeCanto(RegraFerragemDeCanto),
    /// Tubo do cabideiro: ver [`RegraTuboCabideiro`]. Não fura nada.
    TuboCabideiro(RegraTuboCabideiro),
    /// Suporte do tubo do cabideiro: ver [`RegraSuporteCabideiro`].
    SuporteCabideiro(RegraSuporteCabideiro),
    /// Ferragem que não fura nem rasga peça nenhuma (o kit de roldanas da porta de correr, por
    /// exemplo): entra na lista de compras e na ficha da peça, mas não gera usinagem.
    SemUsinagem,
}

/// Aviso repetido em todos os construtores de valores iniciais.
macro_rules! doc_valores_iniciais {
    () => {
        "Valores iniciais da tabela \"Regras de furação\" do documento do núcleo de chapas. \
         **Não foram conferidos com ficha técnica:** são os de uso corrente no mercado, \
         escritos de memória, e precisam ser conferidos no cadastro de cada ferragem antes do \
         primeiro corte real."
    };
}

impl RegraFuracao {
    #[doc = doc_valores_iniciais!()]
    pub fn minifix() -> Self {
        RegraFuracao::Minifix(RegraMinifix::default())
    }
    #[doc = doc_valores_iniciais!()]
    pub fn cavilha() -> Self {
        RegraFuracao::Cavilha(RegraCavilha::default())
    }
    #[doc = doc_valores_iniciais!()]
    pub fn parafuso_montagem() -> Self {
        RegraFuracao::ParafusoMontagem(RegraParafusoMontagem::default())
    }
    #[doc = doc_valores_iniciais!()]
    pub fn dobradica_caneco() -> Self {
        RegraFuracao::DobradicaCaneco(RegraDobradicaCaneco::default())
    }
    #[doc = doc_valores_iniciais!()]
    pub fn corredica_telescopica() -> Self {
        RegraFuracao::CorredicaTelescopica(RegraCorredicaTelescopica::default())
    }
    #[doc = doc_valores_iniciais!()]
    pub fn suporte_prateleira() -> Self {
        RegraFuracao::SuportePrateleira(RegraSuportePrateleira::default())
    }
    #[doc = doc_valores_iniciais!()]
    pub fn puxador() -> Self {
        RegraFuracao::Puxador(RegraPuxador::default())
    }
    #[doc = doc_valores_iniciais!()]
    /// As medidas do pistão são **proposta, a conferir com a ficha técnica do fabricante**.
    pub fn pistao() -> Self {
        RegraFuracao::Pistao(RegraPistao::default())
    }
    #[doc = doc_valores_iniciais!()]
    /// As medidas do trilho são **proposta, a conferir com a ficha técnica do fabricante**.
    pub fn trilho() -> Self {
        RegraFuracao::Trilho(RegraTrilho::default())
    }
    #[doc = doc_valores_iniciais!()]
    /// As medidas do tubo do cabideiro são **proposta, a conferir com a ficha técnica do fabricante**.
    pub fn tubo_cabideiro() -> Self {
        RegraFuracao::TuboCabideiro(RegraTuboCabideiro::default())
    }
    #[doc = doc_valores_iniciais!()]
    /// As medidas do suporte do cabideiro são **proposta, a conferir com a ficha técnica do fabricante**.
    pub fn suporte_cabideiro() -> Self {
        RegraFuracao::SuporteCabideiro(RegraSuporteCabideiro::default())
    }
    /// Regra sem furação (o kit de roldanas): não há medida a conferir.
    pub fn sem_usinagem() -> Self {
        RegraFuracao::SemUsinagem
    }
    #[doc = doc_valores_iniciais!()]
    /// As medidas da dobradiça de ligação são **proposta, a conferir com a ficha técnica do
    /// fabricante**.
    pub fn dobradica_de_ligacao() -> Self {
        RegraFuracao::DobradicaDeLigacao(RegraDobradicaDeLigacao::default())
    }
    #[doc = doc_valores_iniciais!()]
    /// As medidas da ferragem de canto são **proposta, a conferir com a ficha técnica do
    /// fabricante**. Carrossel: os valores de [`RegraFerragemDeCanto::default`].
    pub fn carrossel() -> Self {
        RegraFuracao::FerragemDeCanto(RegraFerragemDeCanto::do_tipo(
            TipoFerragemDeCanto::Carrossel,
        ))
    }
    #[doc = doc_valores_iniciais!()]
    /// As medidas da ferragem de canto são **proposta, a conferir com a ficha técnica do
    /// fabricante**.
    pub fn meia_lua() -> Self {
        RegraFuracao::FerragemDeCanto(RegraFerragemDeCanto::do_tipo(TipoFerragemDeCanto::MeiaLua))
    }
    #[doc = doc_valores_iniciais!()]
    /// As medidas da ferragem de canto são **proposta, a conferir com a ficha técnica do
    /// fabricante**.
    pub fn canto_magico() -> Self {
        RegraFuracao::FerragemDeCanto(RegraFerragemDeCanto::do_tipo(
            TipoFerragemDeCanto::CantoMagico,
        ))
    }
}

const fn d(decimos: i32) -> Medida {
    Medida::de_decimos(decimos)
}

/// Minifix 15: tambor na face interna da base, do tampo ou da prateleira fixa; haste pela
/// borda da mesma chapa; pino na face da lateral. Quantidade por junção conforme a
/// profundidade da junção; primeiro e último a `distancia_extremas` das bordas.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegraMinifix {
    pub diametro_tambor: Medida,
    /// Centro do tambor até a borda que encosta na lateral.
    pub distancia_centro_borda: Medida,
    /// Profundidade do tambor conforme a espessura da chapa: vale a linha de maior
    /// `espessura_minima` que não passa da espessura. Chapa mais fina que todas as linhas:
    /// a regra não serve (erro de verificação).
    pub profundidade_tambor: Vec<ProfundidadeTambor>,
    pub diametro_haste: Medida,
    /// Profundidade do furo da haste pela borda (proposta do programador: igual à distância
    /// do centro do tambor, 34 mm).
    pub profundidade_haste: Medida,
    pub diametro_pino: Medida,
    pub profundidade_pino: Medida,
    /// Quantidade por junção conforme a profundidade da junção.
    pub quantidade: TabelaQuantidade,
    pub distancia_extremas: Medida,
}

impl RegraMinifix {
    /// Profundidade do tambor para a espessura, ou `None` se a regra não serve a ela.
    pub fn profundidade_tambor_para(&self, espessura: Medida) -> Option<Medida> {
        self.profundidade_tambor
            .iter()
            .filter(|p| p.espessura_minima <= espessura)
            .max_by_key(|p| p.espessura_minima)
            .map(|p| p.profundidade)
    }
}

impl Default for RegraMinifix {
    #[doc = doc_valores_iniciais!()]
    /// A tabela de profundidade do tambor (12,5 mm a partir de 15 mm; 13,5 mm a partir de
    /// 18 mm) é proposta do programador.
    fn default() -> Self {
        RegraMinifix {
            diametro_tambor: d(150),
            distancia_centro_borda: d(340),
            profundidade_tambor: vec![
                ProfundidadeTambor {
                    espessura_minima: d(150),
                    profundidade: d(125),
                },
                ProfundidadeTambor {
                    espessura_minima: d(180),
                    profundidade: d(135),
                },
            ],
            diametro_haste: d(80),
            profundidade_haste: d(340),
            diametro_pino: d(50),
            profundidade_pino: d(110),
            quantidade: TabelaQuantidade(vec![
                FaixaQuantidade {
                    ate: Some(d(4000)),
                    quantidade: 2,
                },
                FaixaQuantidade {
                    ate: None,
                    quantidade: 3,
                },
            ]),
            distancia_extremas: d(500),
        }
    }
}

/// Cavilha 8 × 30: borda de uma chapa e face da outra; uma ao lado de cada minifix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegraCavilha {
    pub diametro: Medida,
    pub comprimento: Medida,
    pub profundidade_borda: Medida,
    pub profundidade_face: Medida,
    pub distancia_do_minifix: Medida,
}

impl Default for RegraCavilha {
    #[doc = doc_valores_iniciais!()]
    fn default() -> Self {
        RegraCavilha {
            diametro: d(80),
            comprimento: d(300),
            profundidade_borda: d(200),
            profundidade_face: d(110),
            distancia_do_minifix: d(320),
        }
    }
}

/// Parafuso de montagem: passante na face da lateral, guia na borda da outra chapa; mesmas
/// posições do minifix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegraParafusoMontagem {
    pub diametro_passante: Medida,
    pub escareado: bool,
    pub diametro_guia: Medida,
    pub profundidade_guia: Medida,
}

impl Default for RegraParafusoMontagem {
    #[doc = doc_valores_iniciais!()]
    fn default() -> Self {
        RegraParafusoMontagem {
            diametro_passante: d(70),
            escareado: true,
            diametro_guia: d(50),
            profundidade_guia: d(400),
        }
    }
}

/// Dobradiça de caneco 35: caneco na face interna da porta, calço na lateral.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegraDobradicaCaneco {
    pub diametro_caneco: Medida,
    pub profundidade_caneco: Medida,
    /// Centro do caneco até a borda da porta.
    pub distancia_caneco_borda: Medida,
    pub diametro_furo_calco: Medida,
    pub profundidade_furo_calco: Medida,
    /// Linha dos furos do calço até a borda da frente da lateral.
    pub distancia_calco_borda: Medida,
    /// Distância entre os 2 furos do calço.
    pub distancia_entre_furos_calco: Medida,
    /// Sobreposição de porta a que a dobradiça serve.
    pub sobreposicao: Sobreposicao,
    /// Quantidade por altura da porta.
    pub quantidade: TabelaQuantidade,
    /// Dobradiças extremas a esta distância das pontas; as demais distribuídas por igual.
    pub distancia_extremas: Medida,
}

impl Default for RegraDobradicaCaneco {
    #[doc = doc_valores_iniciais!()]
    fn default() -> Self {
        let faixa = |ate: Option<i32>, quantidade| FaixaQuantidade {
            ate: ate.map(d),
            quantidade,
        };
        RegraDobradicaCaneco {
            diametro_caneco: d(350),
            profundidade_caneco: d(125),
            distancia_caneco_borda: d(225),
            diametro_furo_calco: d(50),
            profundidade_furo_calco: d(120),
            distancia_calco_borda: d(370),
            distancia_entre_furos_calco: d(320),
            sobreposicao: Sobreposicao::Total,
            quantidade: TabelaQuantidade(vec![
                faixa(Some(9000), 2),
                faixa(Some(16000), 3),
                faixa(Some(20000), 4),
                faixa(None, 5),
            ]),
            distancia_extremas: d(1000),
        }
    }
}

/// Dobradiça de ligação da porta de canto em L: caneco na face interna da folha de S e dois
/// furos de base na face interna da folha de P. Os campos são planos (a planilha não edita
/// listas).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegraDobradicaDeLigacao {
    pub diametro_caneco: Medida,
    pub profundidade_caneco: Medida,
    /// Centro do caneco até a borda da folha de S do lado da folha de P.
    pub distancia_caneco_borda: Medida,
    pub diametro_furo_base: Medida,
    pub profundidade_furo_base: Medida,
    /// Centro dos furos de base até a borda da folha de P do lado do canto.
    pub distancia_base_borda: Medida,
    /// Distância entre os dois furos de base, na vertical.
    pub distancia_entre_furos_base: Medida,
    /// Quantidade por altura da folha de S.
    pub quantidade: TabelaQuantidade,
    /// Dobradiças extremas a esta distância das pontas; as demais distribuídas por igual.
    pub distancia_extremas: Medida,
}

impl Default for RegraDobradicaDeLigacao {
    #[doc = doc_valores_iniciais!()]
    fn default() -> Self {
        let faixa = |ate: Option<i32>, quantidade| FaixaQuantidade {
            ate: ate.map(d),
            quantidade,
        };
        RegraDobradicaDeLigacao {
            diametro_caneco: d(350),
            profundidade_caneco: d(125),
            distancia_caneco_borda: d(225),
            diametro_furo_base: d(50),
            profundidade_furo_base: d(120),
            distancia_base_borda: d(370),
            distancia_entre_furos_base: d(320),
            quantidade: TabelaQuantidade(vec![
                faixa(Some(9000), 2),
                faixa(Some(16000), 3),
                faixa(Some(20000), 4),
                faixa(None, 5),
            ]),
            distancia_extremas: d(1000),
        }
    }
}

/// Tipo de ferragem de canto: o modelo de peça (carrossel, meia-lua ou canto mágico). No JSON é
/// o nome em minúsculas (`"carrossel"`, `"meia_lua"`, `"canto_magico"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoFerragemDeCanto {
    Carrossel,
    MeiaLua,
    CantoMagico,
}

/// Como a ferragem de canto se prende: à base e ao tampo do vão, ou à lateral da abertura.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixacaoDeCanto {
    BaseETampo,
    LateralDaAbertura,
}

/// Lado de referência dos furos: o canto do móvel ou a abertura do vão.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LadoDeReferencia {
    Canto,
    Abertura,
}

/// De onde se mede a profundidade dos furos: da frente ou do fundo do vão.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenciaDeProfundidade {
    Frente,
    Fundo,
}

/// Ferragem de canto (carrossel, meia-lua ou canto mágico) num vão livre do canto: a área
/// mínima do vão, a fixação, e a linha de furos (quantos, diâmetro, profundidade e onde ficam).
/// Os campos são planos (a planilha não edita listas). Ver [`RegraFerragemDeCanto::do_tipo`] para
/// os valores iniciais de cada tipo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegraFerragemDeCanto {
    pub tipo: TipoFerragemDeCanto,
    /// Área livre mínima do vão (x, y e z), na folga de dentro do vão.
    pub largura_minima: Medida,
    pub profundidade_minima: Medida,
    pub altura_minima: Medida,
    pub fixacao: FixacaoDeCanto,
    /// Quantidade de furos em cada linha.
    pub furos: u8,
    pub diametro_furo: Medida,
    pub profundidade_furo: Medida,
    /// Distância da face de referência (`lado`) até a linha de furos, para dentro do vão.
    pub distancia_lado: Medida,
    pub lado: LadoDeReferencia,
    /// Distância da face de referência da profundidade (`profundidade`) até a linha de furos.
    pub distancia_profundidade: Medida,
    pub profundidade: ReferenciaDeProfundidade,
    /// Passo dos furos na mesma linha.
    pub distancia_entre_furos: Medida,
    /// Altura do primeiro furo a partir do fundo do vão (só a lateral usa).
    pub altura_primeiro_furo: Medida,
}

impl RegraFerragemDeCanto {
    /// Os valores iniciais de cada tipo de ferragem de canto (tabela de proposta).
    pub fn do_tipo(tipo: TipoFerragemDeCanto) -> Self {
        match tipo {
            TipoFerragemDeCanto::Carrossel => RegraFerragemDeCanto {
                tipo,
                largura_minima: d(8000),
                profundidade_minima: d(5000),
                altura_minima: d(6000),
                fixacao: FixacaoDeCanto::BaseETampo,
                furos: 3,
                diametro_furo: d(40),
                profundidade_furo: d(100),
                distancia_lado: d(4500),
                lado: LadoDeReferencia::Canto,
                distancia_profundidade: d(4500),
                profundidade: ReferenciaDeProfundidade::Fundo,
                distancia_entre_furos: d(320),
                altura_primeiro_furo: d(0),
            },
            TipoFerragemDeCanto::MeiaLua => RegraFerragemDeCanto {
                tipo,
                largura_minima: d(8000),
                profundidade_minima: d(4800),
                altura_minima: d(5000),
                fixacao: FixacaoDeCanto::BaseETampo,
                furos: 3,
                diametro_furo: d(40),
                profundidade_furo: d(100),
                distancia_lado: d(2250),
                lado: LadoDeReferencia::Abertura,
                distancia_profundidade: d(2500),
                profundidade: ReferenciaDeProfundidade::Frente,
                distancia_entre_furos: d(320),
                altura_primeiro_furo: d(0),
            },
            TipoFerragemDeCanto::CantoMagico => RegraFerragemDeCanto {
                tipo,
                largura_minima: d(9000),
                profundidade_minima: d(4800),
                altura_minima: d(5500),
                fixacao: FixacaoDeCanto::LateralDaAbertura,
                furos: 4,
                diametro_furo: d(40),
                profundidade_furo: d(100),
                distancia_lado: d(0),
                lado: LadoDeReferencia::Abertura,
                distancia_profundidade: d(700),
                profundidade: ReferenciaDeProfundidade::Frente,
                distancia_entre_furos: d(320),
                altura_primeiro_furo: d(1000),
            },
        }
    }
}

/// Os valores iniciais são os do carrossel (ver [`RegraFerragemDeCanto::do_tipo`]).
impl Default for RegraFerragemDeCanto {
    #[doc = doc_valores_iniciais!()]
    fn default() -> Self {
        RegraFerragemDeCanto::do_tipo(TipoFerragemDeCanto::Carrossel)
    }
}

/// Corrediça telescópica: lateral da caixa e lateral da gaveta. Comprimento nominal: o maior
/// da faixa (de `comprimento_minimo` a `comprimento_maximo`, de `incremento` em `incremento`)
/// que cabe na profundidade interna menos `folga_traseira`. A validação exige
/// `0 < comprimento_minimo <= comprimento_maximo` e `incremento > 0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegraCorredicaTelescopica {
    /// Folga de cada lado entre a gaveta e a caixa.
    pub folga_lateral: Medida,
    pub diametro_furo: Medida,
    pub profundidade_furo: Medida,
    /// Linha dos furos a partir da frente.
    pub distancia_linha_furos: Medida,
    /// Altura da linha de furos acima da borda de baixo da lateral da gaveta (proposta do
    /// programador: 22,5 mm, o meio de uma corrediça de 45 mm).
    pub altura_linha_furos: Medida,
    /// Passo da furação da lateral (Sistema 32).
    pub passo: Medida,
    /// Distância entre os furos usados ao longo da corrediça (proposta do programador:
    /// 128 mm, 4 passos de 32; a ficha técnica de cada corrediça pode pedir outro).
    pub distancia_entre_furos: Medida,
    pub comprimento_minimo: Medida,
    pub comprimento_maximo: Medida,
    pub incremento: Medida,
    pub folga_traseira: Medida,
}

impl Default for RegraCorredicaTelescopica {
    #[doc = doc_valores_iniciais!()]
    fn default() -> Self {
        RegraCorredicaTelescopica {
            folga_lateral: d(127),
            diametro_furo: d(50),
            profundidade_furo: d(120),
            distancia_linha_furos: d(370),
            altura_linha_furos: d(225),
            passo: d(320),
            distancia_entre_furos: d(1280),
            comprimento_minimo: d(2500),
            comprimento_maximo: d(6000),
            incremento: d(500),
            folga_traseira: d(100),
        }
    }
}

/// Suporte de prateleira: duas linhas de furos em cada lateral do vão.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegraSuportePrateleira {
    pub diametro: Medida,
    pub profundidade: Medida,
    pub distancia_frente: Medida,
    pub distancia_fundo: Medida,
    pub passo: Medida,
    /// Furos acima da posição de cada prateleira.
    pub furos_acima: u8,
    /// Furos abaixo da posição de cada prateleira.
    pub furos_abaixo: u8,
    /// O furo do suporte fica este tanto abaixo da face de baixo da prateleira (proposta do
    /// programador: 3 mm, o pino de 5 mm encosta na prateleira).
    pub queda: Medida,
}

impl Default for RegraSuportePrateleira {
    #[doc = doc_valores_iniciais!()]
    fn default() -> Self {
        RegraSuportePrateleira {
            diametro: d(50),
            profundidade: d(100),
            distancia_frente: d(370),
            distancia_fundo: d(370),
            passo: d(320),
            furos_acima: 3,
            furos_abaixo: 3,
            queda: d(30),
        }
    }
}

/// Puxador: furos passantes na porta ou frente de gaveta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegraPuxador {
    pub diametro: Medida,
    /// Distância entre os furos (96, 128, 160, 192...). Zero = puxador de um furo só.
    pub entre_furos: Medida,
}

impl Default for RegraPuxador {
    #[doc = doc_valores_iniciais!()]
    /// O entre-furos inicial (128 mm) é proposta do programador; vem do cadastro de cada
    /// puxador.
    fn default() -> Self {
        RegraPuxador {
            diametro: d(50),
            entre_furos: d(1280),
        }
    }
}

/// Pistão a gás (articulador) da frente basculante: **um por lateral**. Cada pistão fixa-se
/// na face interna da lateral e na face interna da frente, por dois furos de parafuso em
/// cada uma (alinhados na vertical, no passo do Sistema 32).
///
/// Todas as medidas são **proposta, a conferir com a ficha técnica do fabricante**: cada
/// marca e cada força (N) de pistão pedem outras distâncias.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegraPistao {
    /// Diâmetro dos furos de parafuso (piloto), na lateral e na frente.
    pub diametro_furo: Medida,
    /// Profundidade dos furos na lateral.
    pub profundidade_furo_lateral: Medida,
    /// Profundidade dos furos na frente (menor que a espessura dela: o furo não atravessa).
    pub profundidade_furo_frente: Medida,
    /// Distância entre os dois furos de cada fixação.
    pub distancia_entre_furos: Medida,
    /// Lateral: do centro da fixação até a frente da caixa (a face interna da frente),
    /// medida para dentro da caixa.
    pub distancia_lateral_frente: Medida,
    /// Frente: do centro da fixação até a borda lateral da frente.
    pub distancia_frente_borda: Medida,
    /// Lateral: do centro dos dois furos da fixação até a borda de cima da frente (a das
    /// dobradiças), medida na vertical da caixa.
    pub distancia_topo_lateral: Medida,
    /// Frente: do centro dos dois furos da fixação até a borda de cima da frente (a das
    /// dobradiças).
    pub distancia_topo_frente: Medida,
}

impl Default for RegraPistao {
    #[doc = doc_valores_iniciais!()]
    /// Proposta do programador, a conferir com a ficha técnica do fabricante: furos de
    /// Ø 3 mm, 10 mm na lateral e 8 mm na frente, a 32 mm um do outro; fixação da lateral a
    /// 100 mm da frente, fixação da frente a 50 mm da borda lateral (dentro da lateral de
    /// 18 mm), as duas a 100 mm da borda de cima da frente (na lateral e na frente).
    fn default() -> Self {
        RegraPistao {
            diametro_furo: d(30),
            profundidade_furo_lateral: d(100),
            profundidade_furo_frente: d(80),
            distancia_entre_furos: d(320),
            distancia_lateral_frente: d(1000),
            distancia_frente_borda: d(500),
            distancia_topo_lateral: d(1000),
            distancia_topo_frente: d(1000),
        }
    }
}

/// Tubo do cabideiro: um tubo oblongo de metal preso por suportes nas faces laterais de um vão
/// livre (item do vão, ver [`Item::Cabideiro`](crate::Item::Cabideiro)). O tubo **não fura**
/// nada: quem fura é o suporte. Todas as medidas são **proposta, a conferir com a ficha técnica
/// do fabricante**; nada disto está fixo no motor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegraTuboCabideiro {
    /// O comprimento do tubo é a largura livre do vão menos este desconto (proposta: 4 mm, 2 mm
    /// de cada lado).
    pub comprimento_desconto: Medida,
    /// Do eixo do tubo até a face de baixo da peça de cima do vão, quando o item do cabideiro não
    /// diz outra (proposta: 60 mm).
    pub distancia_topo: Medida,
    /// Largura da seção do tubo, só para desenhar (proposta: 30 mm).
    pub largura_secao: Medida,
    /// Altura da seção do tubo, só para desenhar (proposta: 15 mm).
    pub altura_secao: Medida,
    /// Largura livre a partir da qual o tubo pode flechar (aviso CH028) (proposta: 1000 mm).
    pub largura_maxima_sem_apoio: Medida,
    /// Profundidade livre mínima do vão para o cabideiro (aviso CH029) (proposta: 500 mm).
    pub profundidade_minima: Medida,
    /// Altura livre mínima do vão para o cabideiro (aviso CH029) (proposta: 900 mm).
    pub altura_minima_livre: Medida,
}

/// Suporte do tubo do cabideiro: a peça que prende o tubo na face interna de uma lateral (ou
/// divisória) do vão. Os furos são de face, alinhados na vertical e centrados no eixo do tubo.
/// Todas as medidas são **proposta, a conferir com a ficha técnica do fabricante**.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegraSuporteCabideiro {
    /// Quantidade de furos do suporte (proposta: 2).
    pub furos: u8,
    /// Diâmetro de cada furo (proposta: 3 mm).
    pub diametro_furo: Medida,
    /// Profundidade de cada furo (proposta: 10 mm).
    pub profundidade_furo: Medida,
    /// Distância entre furos, de eixo a eixo, na vertical (proposta: 32 mm).
    pub distancia_entre_furos: Medida,
}

impl Default for RegraTuboCabideiro {
    #[doc = doc_valores_iniciais!()]
    /// **Proposta do programador, a conferir com a ficha técnica do fabricante**: tubo de 30 × 15
    /// mm, 4 mm a menos que o vão, 60 mm do topo, avisos a partir de 1000 mm de vão livre, 500 mm
    /// de profundidade e 900 mm de altura.
    fn default() -> Self {
        RegraTuboCabideiro {
            comprimento_desconto: d(40),
            distancia_topo: d(600),
            largura_secao: d(300),
            altura_secao: d(150),
            largura_maxima_sem_apoio: d(10000),
            profundidade_minima: d(5000),
            altura_minima_livre: d(9000),
        }
    }
}

impl Default for RegraSuporteCabideiro {
    #[doc = doc_valores_iniciais!()]
    /// **Proposta do programador, a conferir com a ficha técnica do fabricante**: 2 furos de
    /// Ø 3 mm e 10 mm de profundidade, a 32 mm um do outro.
    fn default() -> Self {
        RegraSuporteCabideiro {
            furos: 2,
            diametro_furo: d(30),
            profundidade_furo: d(100),
            distancia_entre_furos: d(320),
        }
    }
}

/// Trilho da porta de correr: o **conjunto** do trilho superior e do inferior de um sistema
/// (um item do catálogo = um sistema), com as medidas do fabricante. O motor coloca duas
/// ferragens por frente de correr, uma na peça de cima do vão e outra na de baixo, e cadastre o
/// item com `pecas_por_unidade = 2` para que a lista de compras conte um conjunto por frente e
/// não um por metade.
///
/// Os planos de correr ficam centrados na largura do trilho, a `distancia_entre_planos` um do
/// outro (eixo a eixo). A folha `i` corre no plano `i % planos` e a folha 0 corre no plano de
/// **trás** (decisão do programador: a primeira folha, a da esquerda, fica atrás para que a
/// folha da frente, de quem abre, seja a de índice 1).
///
/// Todas as medidas são **proposta, a conferir com a ficha técnica do fabricante**: cada marca
/// e cada sistema de trilho pedem outras. Nada disto está fixo no motor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegraTrilho {
    /// Quantos planos de correr o trilho tem (2 a [`PLANOS_MAXIMOS_DO_TRILHO`]).
    pub planos: u8,
    /// Distância entre os planos, de eixo a eixo (proposta: 22 mm).
    pub distancia_entre_planos: Medida,
    /// Profundidade total que o trilho ocupa, na direção da frente para o fundo da caixa
    /// (proposta: 45 mm para 2 planos). Precisa caber os planos: `(planos − 1) · distância`.
    pub largura: Medida,
    /// Da frente da caixa até o começo do trilho (proposta: zero).
    pub recuo_frontal: Medida,
    /// A altura da folha é a altura livre entre as faces de baixo e de cima do vão menos este
    /// desconto (roldanas e guias; proposta: 40 mm).
    pub desconto_altura: Medida,
    /// Como o trilho se prende à peça de cima e à de baixo.
    pub fixacao: FixacaoTrilho,
    /// O comprimento do trilho é a largura livre do vão menos este desconto (proposta: zero).
    pub comprimento_desconto: Medida,
}

/// Menor número de planos de correr de um trilho.
pub const PLANOS_MINIMOS_DO_TRILHO: u8 = 2;
/// Maior número de planos de correr de um trilho.
pub const PLANOS_MAXIMOS_DO_TRILHO: u8 = 4;

/// Como o trilho se prende: por parafusos ou encaixado em canal. No JSON a variante vai no
/// campo `tipo`: `{"tipo": "parafusos", ...}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum FixacaoTrilho {
    /// Furos de face (um passo de parafusos) na peça de cima e na de baixo, ao longo do eixo do
    /// trilho (o meio da largura dele). A quantidade é os dois das pontas mais os
    /// intermediários necessários para que o passo não passe de `espacamento_maximo`.
    Parafusos {
        diametro: Medida,
        profundidade: Medida,
        /// Do centro do furo da ponta à ponta do trilho.
        distancia_pontas: Medida,
        espacamento_maximo: Medida,
    },
    /// Um rasgo por plano na face interna da peça de cima e da de baixo, no eixo de cada plano,
    /// ao longo do trilho.
    Canal {
        largura: Medida,
        profundidade: Medida,
    },
}

impl Default for RegraTrilho {
    #[doc = doc_valores_iniciais!()]
    /// **Proposta do programador, a conferir com a ficha técnica do fabricante**: 2 planos a
    /// 22 mm, 45 mm de largura, sem recuo frontal, desconto de altura de 40 mm, parafusos de
    /// Ø 3 mm e 10 mm de profundidade a 50 mm das pontas e no máximo a cada 400 mm, e
    /// comprimento igual à largura livre do vão.
    fn default() -> Self {
        RegraTrilho {
            planos: 2,
            distancia_entre_planos: d(220),
            largura: d(450),
            recuo_frontal: Medida::ZERO,
            desconto_altura: d(400),
            fixacao: FixacaoTrilho::default(),
            comprimento_desconto: Medida::ZERO,
        }
    }
}

impl Default for FixacaoTrilho {
    #[doc = doc_valores_iniciais!()]
    /// Proposta do programador, a conferir com a ficha técnica do fabricante: parafusos de
    /// Ø 3 mm e 10 mm de profundidade, a 50 mm das pontas e no máximo a cada 400 mm.
    fn default() -> Self {
        FixacaoTrilho::Parafusos {
            diametro: d(30),
            profundidade: d(100),
            distancia_pontas: d(500),
            espacamento_maximo: d(4000),
        }
    }
}

impl FixacaoTrilho {
    /// Canal de valores iniciais (proposta do programador, a conferir com a ficha técnica):
    /// 6 mm de largura e 8 mm de profundidade.
    pub fn canal_inicial() -> Self {
        FixacaoTrilho::Canal {
            largura: d(60),
            profundidade: d(80),
        }
    }
}

impl RegraTrilho {
    /// Posição do eixo de cada plano de correr, em Y a partir da frente da caixa, **do plano 0
    /// (o de trás) ao último (o da frente)**: centrados na largura do trilho, a
    /// `distancia_entre_planos` um do outro.
    pub fn eixos_dos_planos(&self) -> Vec<Medida> {
        let n = i32::from(self.planos);
        let meio = self.recuo_frontal + Medida::de_um(self.largura.um() / 2);
        let metade_do_conjunto = Medida::de_um(self.distancia_entre_planos.um() * (n - 1) / 2);
        (0..n)
            .map(|p| meio + metade_do_conjunto - self.distancia_entre_planos * p)
            .collect()
    }

    /// O plano em que a folha `i` corre (`i % planos`; o 0 é o de trás).
    pub fn plano_da_folha(&self, i: usize) -> usize {
        i % usize::from(self.planos.max(1))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn quantidade_de_dobradicas_por_altura() {
        let r = RegraDobradicaCaneco::default();
        let q = |mm: i32| r.quantidade.quantidade_para(d(mm * 10));
        assert_eq!(q(700), Some(2));
        assert_eq!(q(900), Some(2));
        assert_eq!(q(901), Some(3));
        assert_eq!(q(1600), Some(3));
        assert_eq!(q(2000), Some(4));
        assert_eq!(q(2400), Some(5));
    }

    #[test]
    fn quantidade_de_minifix_por_profundidade() {
        let r = RegraMinifix::default();
        assert_eq!(r.quantidade.quantidade_para(d(4000)), Some(2));
        assert_eq!(r.quantidade.quantidade_para(d(5600)), Some(3));
        assert_eq!(TabelaQuantidade(vec![]).quantidade_para(d(1)), None);
    }

    #[test]
    fn profundidade_do_tambor() {
        let r = RegraMinifix::default();
        assert_eq!(r.profundidade_tambor_para(d(150)), Some(d(125)));
        assert_eq!(r.profundidade_tambor_para(d(180)), Some(d(135)));
        assert_eq!(r.profundidade_tambor_para(d(250)), Some(d(135)));
        assert_eq!(r.profundidade_tambor_para(d(120)), None);
    }

    #[test]
    fn valores_iniciais_da_tabela() {
        let RegraFuracao::Minifix(m) = RegraFuracao::minifix() else {
            unreachable!()
        };
        assert_eq!(m.diametro_tambor, d(150));
        assert_eq!(m.distancia_centro_borda, d(340));
        let RegraFuracao::CorredicaTelescopica(c) = RegraFuracao::corredica_telescopica() else {
            unreachable!()
        };
        assert_eq!(c.folga_lateral, Medida::de_um(12_700));
        assert_eq!(
            RegraDobradicaCaneco::default().profundidade_caneco,
            Medida::de_um(12_500)
        );
        assert_eq!(
            RegraDobradicaCaneco::default().distancia_caneco_borda,
            Medida::de_um(22_500)
        );
    }

    fn material_de_teste() -> Material {
        Material {
            nome: "MDF Carvalho".into(),
            codigo: "MDF-CARV".into(),
            revisao: 1,
            codigos_externos: BTreeMap::new(),
            tipo: TipoMaterial::Outro,
            cor: Some([185, 145, 101]),
            textura: None,
            aparencia: None,
        }
    }

    #[test]
    fn a_definir_so_pelos_tres_codigos_exatos() {
        let com_codigo = |codigo: &str| Material {
            codigo: codigo.into(),
            ..material_de_teste()
        };
        assert!(com_codigo(CODIGO_A_DEFINIR).a_definir());
        assert!(com_codigo(CODIGO_A_DEFINIR_FUNDO).a_definir());
        assert!(com_codigo(CODIGO_A_DEFINIR_DESENHO).a_definir());
        assert!(!com_codigo("").a_definir());
        assert!(!com_codigo("MDF-B18").a_definir());
        assert!(!com_codigo("A-DEFINIR").a_definir());
        assert!(!com_codigo("axiordos:a-definir ").a_definir());
        assert!(!com_codigo("axiordos:a-definir-desenho ").a_definir());
    }

    #[test]
    fn material_sem_aparencia_grava_o_mesmo_json_de_antes_e_arquivo_antigo_abre() {
        // Um material de arquivo antigo (sem o campo `aparencia`) abre com `None`...
        let antigo = r#"{"nome":"MDF Carvalho","codigo":"MDF-CARV","revisao":1,"codigos_externos":{},"tipo":{"tipo":"outro"},"cor":[185,145,101],"textura":null}"#;
        let m: Material = serde_json::from_str(antigo).expect("abre");
        assert_eq!(m, material_de_teste());
        // ... e, regravado, não ganha a chave nova: o arquivo é o mesmo.
        let json = serde_json::to_string(&m).unwrap();
        assert!(!json.contains("aparencia"), "{json}");
        assert_eq!(json, antigo);
    }

    #[test]
    fn a_aparencia_do_material_faz_ida_e_volta_e_campos_novos_sao_opcionais() {
        let mut m = material_de_teste();
        m.aparencia = Some(AparenciaMaterial {
            padrao: Some(PadraoMaterial::Madeira {
                cor_clara: [218, 185, 143],
                cor_escura: [138, 98, 56],
                espacamento_mm: 3.0,
                semente: 7,
            }),
            tamanho_mm: Some([2750.0, 1850.0]),
            rugosidade: Some(0.5),
            ..AparenciaMaterial::default()
        });
        let json = serde_json::to_string(&m).unwrap();
        assert!(json.contains("\"tipo\":\"madeira\""), "{json}");
        // Os campos que não foram dados não são gravados.
        assert!(!json.contains("transparencia") && !json.contains("metalico"));
        let volta: Material = serde_json::from_str(&json).unwrap();
        assert_eq!(volta, m);
        // Um padrão sem `semente` no arquivo abre com 0 (campo opcional).
        let p: PadraoMaterial =
            serde_json::from_str(r#"{"tipo":"concreto","cor":[160,160,158]}"#).unwrap();
        assert_eq!(
            p,
            PadraoMaterial::Concreto {
                cor: [160, 160, 158],
                semente: 0
            }
        );
    }

    #[test]
    fn aparencia_antiga_sem_acervo_nem_mapas_regrava_o_mesmo_arquivo() {
        // Arquivo de antes dos campos `acervo` e `mapas`: abre e, regravado, é byte a byte igual.
        let antigo = r#"{"nome":"MDF Carvalho","codigo":"MDF-CARV","revisao":1,"codigos_externos":{},"tipo":{"tipo":"outro"},"cor":[185,145,101],"textura":null,"aparencia":{"tamanho_mm":[2750.0,1850.0],"rugosidade":0.5}}"#;
        let m: Material = serde_json::from_str(antigo).expect("abre");
        let aparencia = m.aparencia.as_ref().expect("aparencia");
        assert_eq!(aparencia.acervo, None);
        assert_eq!(aparencia.mapas, None);
        let json = serde_json::to_string(&m).unwrap();
        assert!(
            !json.contains("acervo") && !json.contains("mapas"),
            "{json}"
        );
        assert_eq!(json, antigo);
    }

    #[test]
    fn origem_do_acervo_e_mapas_fazem_ida_e_volta() {
        let relevo = Id::<Recurso>::novo();
        let rugosidade = Id::<Recurso>::novo();
        let mut m = material_de_teste();
        m.aparencia = Some(AparenciaMaterial {
            acervo: Some(OrigemAcervo {
                id: "ambientcg/Wood049".into(),
                revisao: 2,
                licenca: "CC0-1.0".into(),
            }),
            mapas: Some(MapasMaterial {
                relevo: Some(relevo),
                rugosidade: Some(rugosidade),
            }),
            ..AparenciaMaterial::default()
        });
        let json = serde_json::to_string(&m).unwrap();
        assert!(
            json.contains(r#""acervo":{"id":"ambientcg/Wood049","revisao":2,"licenca":"CC0-1.0"}"#),
            "{json}"
        );
        let volta: Material = serde_json::from_str(&json).unwrap();
        assert_eq!(volta, m);

        // Só um dos mapas: o outro não é gravado.
        let mut so_relevo = m.clone();
        so_relevo.aparencia.as_mut().unwrap().mapas = Some(MapasMaterial {
            relevo: Some(relevo),
            rugosidade: None,
        });
        let json = serde_json::to_string(&so_relevo).unwrap();
        assert!(!json.contains("rugosidade"), "{json}");
        let volta: Material = serde_json::from_str(&json).unwrap();
        assert_eq!(volta, so_relevo);
    }
}
