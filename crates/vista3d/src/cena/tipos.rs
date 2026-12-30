//! Os tipos da cena: a chave de cena importada, a referência do objeto do projeto, a ferragem, o papel
//! para a IA e a aparência do material.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use importador::Cena as CenaImportada;
use modelo::{
    Abertura, Chapa, FerragemAplicada, Id, Laje, Material, Movel, ObjetoLivre, ObjetoMalha, Parede,
    Pilar, Recurso, Transformacao, Viga,
};

use crate::matematica::V3;

use super::malha::MalhaMundo;

/// Qual versão do recurso de um [`ObjetoMalha`] foi lida na cena: a versão limpa (padrão,
/// apontada por [`ObjetoMalha::recurso`]) ou o arquivo original preservado
/// ([`ObjetoMalha::recurso_original`]).
///
/// Partes (`ParteDaMalha`) e sugestões de chapa são sempre calculadas sobre a versão [`Self::Limpo`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VersaoDoRecurso {
    /// A versão limpa (`ObjetoMalha::recurso`).
    Limpo,
    /// O arquivo original (`ObjetoMalha::recurso_original`), quando preservado.
    Original,
}

/// Qual cena importada serve a um objeto de malha: o recurso e a unidade escolhida na
/// importação ([`ObjetoMalha::mm_por_unidade`]). O mesmo arquivo importado duas vezes com
/// unidades diferentes dá duas cenas (as medições e a separação de corpos dependem da
/// unidade, e as partes ocultas apontam para os índices de cada leitura).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChaveCena {
    /// O recurso (conteúdo do modelo) no projeto.
    pub recurso: Id<Recurso>,
    /// Bits do `f64` de `mm_por_unidade` (comparável e ordenável); `None` = a do arquivo.
    unidade: Option<u64>,
    /// Qual versão do recurso foi lida (limpo ou original).
    pub versao: VersaoDoRecurso,
}

impl ChaveCena {
    /// A chave de um recurso (versão limpa) lido com a unidade dada (`None` = a do arquivo).
    pub fn nova(recurso: Id<Recurso>, mm_por_unidade: Option<f64>) -> Self {
        Self::com_versao(recurso, mm_por_unidade, VersaoDoRecurso::Limpo)
    }

    /// A chave de um recurso lido com a unidade e a versão (limpo ou original) dadas.
    pub fn com_versao(
        recurso: Id<Recurso>,
        mm_por_unidade: Option<f64>,
        versao: VersaoDoRecurso,
    ) -> Self {
        ChaveCena {
            recurso,
            unidade: mm_por_unidade.map(f64::to_bits),
            versao,
        }
    }

    /// A chave da cena da versão limpa de um objeto de malha.
    pub fn do_objeto(objeto: &ObjetoMalha) -> Self {
        Self::nova(objeto.recurso, objeto.mm_por_unidade)
    }

    /// A chave da cena da versão original de um objeto de malha, quando preservada.
    pub fn do_original(objeto: &ObjetoMalha) -> Option<Self> {
        objeto
            .recurso_original
            .map(|r| Self::com_versao(r, objeto.mm_por_unidade, VersaoDoRecurso::Original))
    }

    /// A unidade da chave (`None` = a do arquivo).
    pub fn mm_por_unidade(&self) -> Option<f64> {
        self.unidade.map(f64::from_bits)
    }

    /// Qual versão do recurso esta chave representa.
    pub fn versao(&self) -> VersaoDoRecurso {
        self.versao
    }
}

/// Cenas importadas por recurso e unidade (o que o projeto não guarda).
pub type CenasImportadas = BTreeMap<ChaveCena, Arc<CenaImportada>>;

/// Malha de um objeto de modelo livre, pronta para a cena: a malha em mm **no sistema local** do objeto
/// (a posição dele na obra é aplicada pela cena). Quem monta é o editor, que converte a malha do
/// `modelo_livre`: a vista não conhece o núcleo. `malha.aparencias` indexa `aparencias` desta malha
/// (1 a n, como [`IdAparencia`]; 0 = só a cor de `malha.cores`).
#[derive(Clone, Debug, PartialEq)]
pub struct MalhaDoModeloLivre {
    pub malha: MalhaMundo,
    pub aparencias: Vec<Aparencia>,
    /// O material do projeto que cada aparência de `aparencias` representa (em paralelo, pelo índice). Quem
    /// manda é a referência e não a cor: trocar a cor, a foto ou o nome do material no projeto muda a face sem
    /// refazer a malha. Lista curta ou vazia vale `None` no que faltar.
    pub do_projeto: Vec<Option<Id<Material>>>,
    /// As arestas soltas (sem face), como pares de índices em `malha.posicoes`: vêm do núcleo do modelo livre e
    /// não se deduzem dos triângulos (a triangulação de uma face com furo tem diagonais que não são arestas).
    pub soltas: Vec<[u32; 2]>,
}

/// As malhas dos objetos de modelo livre do projeto, por id. Quem não tem modelo livre passa o mapa vazio.
/// Em [`CenaVista::montar_com_cache`](super::CenaVista::montar_com_cache), o `Arc` deixa a sessão
/// reaproveitar a malha entre as montagens da cena.
pub type MalhasDoModeloLivre = BTreeMap<Id<ObjetoLivre>, Arc<MalhaDoModeloLivre>>;

/// De que objeto do projeto vem um objeto da cena.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReferenciaObjeto {
    /// Uma chapa de um móvel.
    Chapa { chapa: Id<Chapa>, movel: Id<Movel> },
    /// Uma decoração importada (todos os nós da cena importada são um objeto só).
    Decoracao { malha: Id<ObjetoMalha> },
    /// Um objeto de modelo livre do projeto. A malha vem de [`MalhasDoModeloLivre`] (o editor a
    /// tesselou). É modelagem do usuário: trava forma e material, como um móvel ([`TipoIa::Chapa`]).
    ModeloLivre { objeto: Id<ObjetoLivre> },
    /// Uma ferragem de um móvel desenhada como peça simples (o tubo do cabideiro do vão `no`).
    /// Não é chapa: nenhuma lista de peças, plano, etiqueta, DXF ou orçamento sai daqui.
    Ferragem { movel: Id<Movel>, no: u32 },
    /// Uma ferragem de móvel desenhada a partir dos furos dela (dobradiça, corrediça, puxador,
    /// trilho, pistão e as demais; ver
    /// [`CenaVista::acrescentar_ferragens_desenhadas`](super::CenaVista::acrescentar_ferragens_desenhadas)).
    /// É peça do móvel como o tubo: clicar seleciona o móvel e nenhuma lista de chapas, etiqueta, DXF
    /// ou orçamento sai daqui.
    FerragemDesenhada {
        movel: Id<Movel>,
        ferragem: Id<FerragemAplicada>,
    },
    /// Um pilar estrutural da obra (`IfcColumn`).
    Pilar { pilar: Id<Pilar> },
    /// Uma viga estrutural da obra (`IfcBeam`).
    Viga { viga: Id<Viga> },
    /// Uma laje estrutural da obra (`IfcSlab`).
    Laje { laje: Id<Laje> },
    /// Uma cobertura (telhado e eventual platibanda).
    Cobertura { cobertura: Id<modelo::Cobertura> },
    /// Um piso de cômodo, sobre o contorno do cômodo (ou a região do piso). Só se desenha.
    Piso { piso: Id<modelo::Piso> },
    /// Um forro de cômodo, sobre o contorno do cômodo (ou a região do forro). Só se desenha.
    Forro { forro: Id<modelo::Forro> },
    /// Um ponto técnico (tomada, interruptor, ponto de água...) desenhado como marcador. Só se desenha.
    Ponto { ponto: Id<modelo::Ponto> },
    /// Uma escada ou rampa.
    Escada { escada: Id<modelo::Escada> },
    /// Parede do projeto (com material padrão ou visual aplicado nas faces).
    Parede { parede: Id<Parede> },
    /// Porta ou janela de uma parede (PR 8): a esquadria 3D no vão. Clicar nela seleciona a ABERTURA
    /// (a mesma que a planta seleciona), nunca a parede. Vão sem folha não tem esquadria.
    Abertura { abertura: Id<Abertura> },
    /// Bancada visual sobre um móvel (estritamente visual, não entra em fabricação).
    Bancada { movel: Id<Movel> },
}

/// Uma ferragem de móvel para a cena (ver
/// [`CenaVista::acrescentar_ferragens`](super::CenaVista::acrescentar_ferragens)): uma caixa
/// orientada como as chapas. `local` leva a caixa (o canto mínimo na origem, eixos X, Y e Z) ao
/// sistema do **móvel**: a transformação do trecho (o trecho em L ou U sai reto e é girado até o
/// lugar dele) composta com a translação do canto. O móvel leva o sistema do móvel ao mundo
/// (`movel.posicao`), como faz com as chapas. Em móvel de um trecho só, `local` é só a translação.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FerragemNaCena {
    pub movel: Id<Movel>,
    /// O nó do vão da ferragem (com o móvel, identifica o objeto).
    pub no: u32,
    /// Da caixa ao sistema do móvel.
    pub local: Transformacao,
    /// Comprimento (X), largura (Y) e altura (Z) da caixa, em mm.
    pub tamanho: V3,
}

/// Um desenho 3D de ferragem de móvel (dobradiça, corrediça, puxador, trilho e as demais), já em
/// triângulos no
/// sistema do **móvel** (mm). Quem monta é o editor, a partir da furação das chapas (ver
/// `chapas::forma3d::desenhar_ferragens`): a vista só desenha e não conhece as regras de furação.
/// Ver [`CenaVista::acrescentar_ferragens_desenhadas`](super::CenaVista::acrescentar_ferragens_desenhadas).
#[derive(Clone, Debug, PartialEq)]
pub struct FerragemDesenhadaNaCena {
    pub movel: Id<Movel>,
    pub ferragem: Id<FerragemAplicada>,
    /// A chapa que "carrega" o desenho (a porta na dobradiça e no puxador, a lateral da gaveta na
    /// corrediça): a vista move e oculta o desenho junto com ela.
    pub portadora: Option<Id<Chapa>>,
    /// Nome do item do catálogo.
    pub nome: String,
    /// Os triângulos, no sistema do móvel.
    pub triangulos: Vec<[[f64; 3]; 3]>,
}

/// O que um objeto é, para os passes da IA ([`crate::exportacao`]): decide, com as regras de
/// [`crate::exportacao::RegrasDeClasse`], se a forma, a cor e o veio dele são **travados** ou
/// **livres**.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TipoIa {
    /// Peça fabricada de um móvel (chapa, porta, frente, puxador, bancada).
    Chapa,
    /// Decoração e eletrodoméstico, cuba, torneira...: o que não é fabricado por nós.
    Decoracao,
    /// Parede, piso, teto, azulejo, caixilho: a envoltória do ambiente.
    Ambiente,
}

/// O papel de um objeto da cena nos passes da IA, quando a regra padrão (pela
/// [`ReferenciaObjeto`]) não serve: o **grupo** a que ele pertence (um móvel inteiro, uma
/// geladeira, o piso...) e o tipo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PapelIa {
    /// Rótulo do grupo (único na cena): as chapas de um móvel têm o nome dele.
    pub grupo: String,
    pub tipo: TipoIa,
}

/// Índice na tabela de aparências da cena: `0` = "sem aparência" (vale só a cor do triângulo);
/// `n > 0` = `CenaVista::aparencias[n - 1]`.
pub type IdAparencia = u32;

/// Rugosidade padrão das chapas (MDF e laminado melamínico semifosco).
pub const RUGOSIDADE_PADRAO_CHAPA: f32 = 0.55;
/// Rugosidade padrão de decorações importadas e de triângulos sem aparência.
pub const RUGOSIDADE_PADRAO_DECORACAO: f32 = 0.6;

/// Ajuste do veio de uma textura: rotação extra e distância entre repetições.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VeioAparencia {
    /// Rotação do padrão no plano da face, em graus (além da que o [`Veio`](modelo::Veio) da chapa
    /// já dá).
    pub direcao_graus: f32,
    /// Distância, em milímetros, entre repetições da textura ao longo do veio (0 = a da textura).
    pub escala_mm: f32,
}

/// Aparência de superfície: material **metal-rugosidade** (o modelo PBR do glTF).
///
/// `textura_cor` indexa [`CenaVista::texturas`](super::CenaVista::texturas); `veio` gira/escala o
/// padrão; `transparencia` > 0 manda o objeto para o passe transparente (vidro); `reflexo` > 0,5
/// marca um espelho plano.
#[derive(Clone, Debug, PartialEq)]
pub struct Aparencia {
    pub nome: String,
    /// Cor base RGBA em sRGB. O alfa é a opacidade (ainda ignorada).
    pub cor_base: [u8; 4],
    /// 0 = espelho perfeito, 1 = totalmente fosco.
    pub rugosidade: f32,
    /// 0 = dielétrico (madeira, tinta, plástico), 1 = metal.
    pub metalico: f32,
    /// Cor da emissão, linear (0 a 1 por canal).
    pub emissao: [f32; 3],
    /// Luminância da emissão em cd/m² (nits); 0 = não emite.
    pub intensidade_emissao: f32,
    /// Índice (a partir de 0) em [`CenaVista::texturas`](super::CenaVista::texturas). Com textura, a
    /// cor vem dela (a `cor_base` fica como cor de reserva se a textura não puder ser lida).
    pub textura_cor: Option<u32>,
    /// Ajuste extra do padrão: gira a textura (`direcao_graus`) e troca a distância, em mm, entre
    /// as repetições ao longo do veio (`escala_mm`). Sem ele, vale o tamanho da textura.
    pub veio: Option<VeioAparencia>,
    /// 0 = opaco, 1 = totalmente transparente (vidro, passe transparente com Fresnel).
    pub transparencia: f32,
    /// 0 = só o reflexo do ambiente, 1 = espelho (reflexo planar do maior espelho visível).
    pub reflexo: f32,
}

impl Aparencia {
    /// Aparência opaca de dielétrico ou metal, sem emissão.
    pub fn opaca(nome: &str, cor_base: [u8; 3], rugosidade: f32, metalico: f32) -> Self {
        Aparencia {
            nome: nome.to_string(),
            cor_base: [cor_base[0], cor_base[1], cor_base[2], 255],
            rugosidade: rugosidade.clamp(0.0, 1.0),
            metalico: metalico.clamp(0.0, 1.0),
            emissao: [0.0; 3],
            intensidade_emissao: 0.0,
            textura_cor: None,
            veio: None,
            transparencia: 0.0,
            reflexo: 0.0,
        }
    }

    /// A aparência "só cor" de um triângulo sem aparência própria.
    pub fn da_cor(cor: [u8; 4]) -> Self {
        Aparencia::opaca(
            "cor",
            [cor[0], cor[1], cor[2]],
            RUGOSIDADE_PADRAO_DECORACAO,
            0.0,
        )
    }
}

/// Trechos da malha de um objeto que são cópias rígidas um do outro (peça repetida dentro de um modelo importado).
#[derive(Clone, Debug, PartialEq)]
pub struct GrupoInterno {
    /// Triângulos da primeira cópia, em `ObjetoVista::malha`.
    pub base: Range<u32>,
    /// As outras cópias: os triângulos delas e a transformação que leva a base (no mundo) até elas.
    pub copias: Vec<(Range<u32>, Transformacao)>,
}
