//! A cena como a vista 3D e o editor a enxergam: uma lista de objetos selecionáveis, cada um
//! com malha de triângulos e arestas **em coordenadas do mundo, em `f64`** (milímetros,
//! Z para cima).
//!
//! Monta a partir de um [`Projeto`]: cada chapa vira uma caixa (a posição do móvel composta
//! com a da chapa) e cada decoração importada ([`ObjetoMalha`]) vira uma malha. As cenas
//! importadas não ficam no projeto (o `modelo` só guarda o [`Recurso`]); quem chama passa as
//! cenas lidas por recurso.
//!
//! Cada objeto recebe um **id numérico** (`u32`, a partir de 1; 0 é "nada") que é a cor do
//! pixel na imagem de id. [`ReferenciaObjeto`] diz de que objeto do projeto ele veio.
//!
//! Cada triângulo tem uma **cor** (usada pelos modos de modelagem e pelo Maquete) e, opcional,
//! um **índice de aparência** ([`IdAparencia`]) numa tabela da cena ([`CenaVista::aparencias`]).
//! A aparência é o material metal-rugosidade (o modelo PBR do glTF) que o modo Realista usa. Quem
//! não preenche aparências continua funcionando: o índice 0 quer dizer "só a cor".
//!
//! **Texturas** (modo Realista): cada [`Aparencia`] pode apontar para uma [`TexturaCena`] da tabela
//! [`CenaVista::texturas`] (gerada por código ou foto do catálogo). Os **UV** vão **em mm** na malha
//! ([`MalhaMundo::uvs`]) e a GPU divide pelo tamanho físico da textura; com isso a escala é real e o
//! **veio** segue o [`Veio`] da chapa (ver [`MalhaMundo::caixa_orientada_veio`]). Malha sem UV usa
//! projeção por caixa (o eixo dominante da normal). O sombreado é por face.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use importador::Cena as CenaImportada;
use modelo::{
    Abertura, Chapa, FerragemAplicada, Id, ImpressaoDaParte, LadoReferencia, Laje, Material,
    Medida, Movel, ObjetoLivre, ObjetoMalha, PadraoMaterial, Papel, Parede, ParteDaMalha,
    PerfilPilar, Pilar, PontoPlanta, Projeto, Recurso, TipoMaterial, Transformacao, Usinagem, Veio,
    Viga,
};

use crate::realista::indireta::cor_media;
use crate::realista::texturas::{
    ImagemDoCatalogo, MapaDeRugosidade, MapasFoto, TexturaCena, fnv1a64,
};

use crate::matematica::{Caixa3, Mat4, V3, cruz, dot, normalizar, subtrair, transformar_ponto};

/// Qual cena importada serve a um objeto de malha: o recurso e a unidade escolhida na
/// importação ([`ObjetoMalha::mm_por_unidade`]). O mesmo arquivo importado duas vezes com
/// unidades diferentes dá duas cenas (as medições e a separação de corpos dependem da
/// unidade, e as partes ocultas apontam para os índices de cada leitura).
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
/// Em [`CenaVista::montar_com_cache`], o `Arc` deixa a sessão reaproveitar a malha entre as montagens da cena.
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
    /// trilho, pistão e as demais; ver [`CenaVista::acrescentar_ferragens_desenhadas`]). É peça
    /// do móvel como o tubo: clicar seleciona o móvel e nenhuma lista de chapas, etiqueta, DXF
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

/// Uma ferragem de móvel para a cena (ver [`CenaVista::acrescentar_ferragens`]): uma caixa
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
/// Ver [`CenaVista::acrescentar_ferragens_desenhadas`].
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
    /// Rotação do padrão no plano da face, em graus (além da que o [`Veio`] da chapa já dá).
    pub direcao_graus: f32,
    /// Distância, em milímetros, entre repetições da textura ao longo do veio (0 = a da textura).
    pub escala_mm: f32,
}

/// Aparência de superfície: material **metal-rugosidade** (o modelo PBR do glTF).
///
/// `textura_cor` indexa [`CenaVista::texturas`]; `veio` gira/escala o padrão; `transparencia` > 0
/// manda o objeto para o passe transparente (vidro); `reflexo` > 0,5 marca um espelho plano.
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
    /// Índice (a partir de 0) em [`CenaVista::texturas`]. Com textura, a cor vem dela (a
    /// `cor_base` fica como cor de reserva se a textura não puder ser lida).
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

/// Malha em coordenadas do mundo: vértices soldados, triângulos, cor por triângulo e arestas.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MalhaMundo {
    pub posicoes: Vec<V3>,
    pub triangulos: Vec<[u32; 3]>,
    /// Cor RGBA (sRGB) de cada triângulo.
    pub cores: Vec<[u8; 4]>,
    /// Aparência de cada triângulo ([`IdAparencia`]). Pode ficar **vazio** (ou mais curto que
    /// `triangulos`): triângulo sem entrada vale 0, "só a cor".
    pub aparencias: Vec<IdAparencia>,
    /// Coordenadas de textura de cada canto de cada triângulo (`[u, v]`, com `u` ao longo do veio),
    /// no sistema local da peça. Nas chapas são **em mm**. Nas decorações importadas com textura são
    /// **normalizadas** (1 = uma imagem), e a textura delas cobre 1 mm (`tamanho_mm` = `[1, 1]`), então
    /// o desenho divide pelo mesmo número nos dois casos (veja [`CenaVista::montar_com_imagens`]).
    /// Pode ficar **vazio**: o Realista usa então a projeção por caixa ([`projecao_por_caixa`]).
    pub uvs: Vec<[[f32; 2]; 3]>,
    /// Arestas de contorno e de quina, por índice de vértice.
    pub arestas: Vec<[u32; 2]>,
}

/// Um triângulo da sopa de [`MalhaMundo::de_sopa_com_uvs`]: posições, cor, aparência e os UV de cada
/// canto (`None` = sem UV).
pub type TrianguloDeSopa = ([V3; 3], [u8; 4], IdAparencia, Option<[[f32; 2]; 3]>);

/// Monta uma [`MalhaMundo`] triângulo a triângulo, sem juntar a sopa numa lista antes, com a mesma
/// soldagem (tolerância de 1/1000 mm). Os descartes e a ordem dos triângulos estão em
/// [`empurrar`](Self::empurrar). A tabela `indice` só existe durante a montagem;
/// [`terminar`](Self::terminar) a solta antes do resto.
///
/// A lista de UV nasce no primeiro triângulo que tem UV, mesmo que ele seja descartado depois: os
/// triângulos aceitos antes dele levam zeros. Sem nenhum UV, a malha não tem `uvs`, e uma decoração
/// sem textura não paga nada por ela.
#[derive(Default)]
struct MontadorDeMalha {
    malha: MalhaMundo,
    indice: HashMap<[i64; 3], u32>,
    normais: Vec<V3>,
    com_uvs: bool,
}

impl MontadorDeMalha {
    /// Aceita o triângulo, ou o descarta, na ordem em que ele chega.
    fn empurrar(
        &mut self,
        tri: [V3; 3],
        cor: [u8; 4],
        aparencia: IdAparencia,
        uv: Option<[[f32; 2]; 3]>,
    ) {
        if uv.is_some() && !self.com_uvs {
            self.com_uvs = true;
            self.malha.uvs = vec![[[0.0; 2]; 3]; self.malha.triangulos.len()];
        }
        if tri.iter().any(|p| p.iter().any(|c| !c.is_finite())) {
            return;
        }
        let n = cruz(subtrair(tri[1], tri[0]), subtrair(tri[2], tri[0]));
        if dot(n, n) < 1e-12 {
            return;
        }
        let malha = &mut self.malha;
        let mut ids = [0u32; 3];
        for (k, p) in tri.iter().enumerate() {
            let chave = [
                (p[0] * 1000.0).round() as i64,
                (p[1] * 1000.0).round() as i64,
                (p[2] * 1000.0).round() as i64,
            ];
            ids[k] = *self.indice.entry(chave).or_insert_with(|| {
                malha.posicoes.push(*p);
                (malha.posicoes.len() - 1) as u32
            });
        }
        if ids[0] == ids[1] || ids[1] == ids[2] || ids[0] == ids[2] {
            return;
        }
        self.malha.triangulos.push(ids);
        self.malha.cores.push(cor);
        self.malha.aparencias.push(aparencia);
        if self.com_uvs {
            self.malha.uvs.push(uv.unwrap_or([[0.0; 2]; 3]));
        }
        self.normais.push(normalizar(n));
    }

    /// Quantos triângulos foram aceitos até agora (também os trechos de nó usam).
    fn triangulos(&self) -> u32 {
        self.malha.triangulos.len() as u32
    }

    /// Fecha a malha: solta a tabela de soldagem e faz o fim de antes (aparências todas 0 viram
    /// lista vazia, depois as arestas e a folga de memória).
    fn terminar(self) -> MalhaMundo {
        let MontadorDeMalha {
            mut malha,
            indice,
            normais,
            ..
        } = self;
        drop(indice);
        if malha.aparencias.iter().all(|a| *a == 0) {
            malha.aparencias.clear();
        }
        malha.arestas = arestas_de(&malha.triangulos, &normais);
        drop(normais);
        malha.enxugar();
        malha
    }
}

/// Um eixo do sistema local de uma peça.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EixoLocal {
    X,
    Y,
    Z,
}

impl EixoLocal {
    const fn indice(self) -> usize {
        match self {
            EixoLocal::X => 0,
            EixoLocal::Y => 1,
            EixoLocal::Z => 2,
        }
    }

    /// O eixo local ao longo do qual corre o veio de uma chapa: `Comprimento` = X, `Largura` = Y.
    /// **`Indiferente` vale X** (a convenção do `CH001`: o veio corre ao longo do comprimento).
    pub const fn do_veio(veio: Veio) -> Self {
        match veio {
            Veio::Largura => EixoLocal::Y,
            Veio::Comprimento | Veio::Indiferente => EixoLocal::X,
        }
    }
}

/// UV (mm) de um ponto local `p` de uma face de uma caixa `dims = [c, l, e]` cuja normal é o eixo
/// `normal`. Os dois eixos do plano da face dão `(u, v)`; o `u` é o do veio se ele estiver no plano
/// (o veio continua pelas bordas); se o veio é a normal (o topo do veio, a face de corte), vale o
/// eixo do plano de maior extensão.
fn uv_da_face(p: V3, normal: usize, dims: [f64; 3], veio: EixoLocal) -> [f32; 2] {
    let (a, b) = match normal {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let (u, v) = if veio.indice() == a {
        (a, b)
    } else if veio.indice() == b {
        (b, a)
    } else if dims[a] >= dims[b] {
        (a, b)
    } else {
        (b, a)
    };
    [p[u] as f32, p[v] as f32]
}

/// UV por projeção em caixa, para malhas sem UV: cada triângulo usa o plano do eixo dominante da
/// normal (`z` → `(x, y)`, `y` → `(x, z)`, `x` → `(y, z)`), com as posições relativas a `origem`
/// (o canto da caixa do objeto, para os números ficarem pequenos em `f32`).
pub fn projecao_por_caixa(tri: [V3; 3], normal: V3, origem: V3) -> [[f32; 2]; 3] {
    let (ax, ay, az) = (normal[0].abs(), normal[1].abs(), normal[2].abs());
    let eixos = if az >= ax && az >= ay {
        (0, 1)
    } else if ay >= ax {
        (0, 2)
    } else {
        (1, 2)
    };
    let uv = |p: V3| {
        [
            (p[eixos.0] - origem[eixos.0]) as f32,
            (p[eixos.1] - origem[eixos.1]) as f32,
        ]
    };
    [uv(tri[0]), uv(tri[1]), uv(tri[2])]
}

/// Ângulo acima do qual a aresta entre duas faces é desenhada.
pub const ANGULO_ARESTA_GRAUS: f64 = 30.0;

impl MalhaMundo {
    /// Caixa `[0, c] × [0, l] × [0, e]` num sistema local, levada ao mundo por `t`.
    pub fn caixa_orientada(t: &Transformacao, c: f64, l: f64, e: f64, cor: [u8; 4]) -> Self {
        let locais: [V3; 8] = [
            [0.0, 0.0, 0.0],
            [c, 0.0, 0.0],
            [c, l, 0.0],
            [0.0, l, 0.0],
            [0.0, 0.0, e],
            [c, 0.0, e],
            [c, l, e],
            [0.0, l, e],
        ];
        let posicoes: Vec<V3> = locais.iter().map(|p| t.aplicar(*p)).collect();
        let triangulos: Vec<[u32; 3]> = vec![
            [0, 2, 1],
            [0, 3, 2], // z = 0
            [4, 5, 6],
            [4, 6, 7], // z = e
            [0, 1, 5],
            [0, 5, 4], // y = 0
            [3, 7, 6],
            [3, 6, 2], // y = l
            [0, 4, 7],
            [0, 7, 3], // x = 0
            [1, 2, 6],
            [1, 6, 5], // x = c
        ];
        let arestas: Vec<[u32; 2]> = vec![
            [0, 1],
            [1, 2],
            [2, 3],
            [3, 0],
            [4, 5],
            [5, 6],
            [6, 7],
            [7, 4],
            [0, 4],
            [1, 5],
            [2, 6],
            [3, 7],
        ];
        MalhaMundo {
            cores: vec![cor; triangulos.len()],
            aparencias: Vec::new(),
            uvs: Vec::new(),
            posicoes,
            triangulos,
            arestas,
        }
    }

    /// Como [`caixa_orientada`](Self::caixa_orientada), com UV em mm no sistema **local** da caixa
    /// (como a chapa: `x` = comprimento, `y` = largura, `z` = espessura), com o veio ao longo de
    /// `veio`. As duas faces largas levam `(veio, outro eixo)`; as bordas, o veio contínuo da face
    /// vizinha; a face de corte do veio leva o eixo mais longo como `u`. Girar o `veio` gira o
    /// padrão (ver os testes).
    pub fn caixa_orientada_veio(
        t: &Transformacao,
        c: f64,
        l: f64,
        e: f64,
        cor: [u8; 4],
        veio: EixoLocal,
    ) -> Self {
        let mut m = Self::caixa_orientada(t, c, l, e, cor);
        let locais: [V3; 8] = [
            [0.0, 0.0, 0.0],
            [c, 0.0, 0.0],
            [c, l, 0.0],
            [0.0, l, 0.0],
            [0.0, 0.0, e],
            [c, 0.0, e],
            [c, l, e],
            [0.0, l, e],
        ];
        // Eixo da normal de cada par de triângulos da caixa: z, z, y, y, x, x.
        const NORMAL_DO_PAR: [usize; 6] = [2, 2, 1, 1, 0, 0];
        m.uvs = m
            .triangulos
            .iter()
            .enumerate()
            .map(|(i, tri)| {
                let n = NORMAL_DO_PAR[i / 2];
                let uv = |k: u32| uv_da_face(locais[k as usize], n, [c, l, e], veio);
                [uv(tri[0]), uv(tri[1]), uv(tri[2])]
            })
            .collect();
        m
    }

    /// Malha de uma chapa **com recortes**, por partes retangulares `partes` (`[x0, x1, y0, y1]` em
    /// mm, no sistema local da chapa, como [`modelo::Chapa::partes_retangulares`]).
    ///
    /// Cada parte dá só as faces de **cima** e de **baixo** (z = e e z = 0). As faces **laterais**
    /// são as do contorno do conjunto das partes ([`lados_de_partes`]): um quad por lado inteiro, de
    /// z = 0 a z = e, com a normal para fora da matéria. Assim a junção entre duas partes não tem
    /// face interna, e a face de um recorte fica só na beira dele.
    ///
    /// O UV sai no sistema **da chapa inteira** (`c × l × e`), não no da parte: o veio segue por
    /// todas as partes, como na chapa sem recorte. As arestas são o contorno: cada lado inteiro em
    /// cima e em baixo, e uma vertical em cada quina. A junção entre duas partes não é aresta. Com
    /// uma parte só, a malha é a de [`caixa_orientada_veio`](Self::caixa_orientada_veio).
    pub fn caixa_de_partes_veio(
        t: &Transformacao,
        c: f64,
        l: f64,
        e: f64,
        partes: &[[f64; 4]],
        cor: [u8; 4],
        veio: EixoLocal,
    ) -> Self {
        // Os quatro triângulos de cima e de baixo da caixa (`caixa_orientada`: pares z = 0 e z = e).
        const DE_CIMA_E_DE_BAIXO: [[usize; 3]; 4] = [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7]];
        let partes_um = partes_em_um(partes);
        let lados = lados_de_partes(&partes_um, um_de_mm(c), um_de_mm(l));
        let mut posicoes: Vec<V3> = Vec::new();
        let mut indice: HashMap<[u64; 3], u32> = HashMap::new();
        // Faces a triangular: (três pontos locais, eixo da normal). Os oito cantos de cada parte
        // entram na ordem da caixa, para uma parte só sair igual a `caixa_orientada`.
        let mut faces: Vec<([V3; 3], usize)> = Vec::new();
        for [x0, x1, y0, y1] in partes_um.iter().map(|p| p.map(mm_de_um)) {
            let locais: [V3; 8] = [
                [x0, y0, 0.0],
                [x1, y0, 0.0],
                [x1, y1, 0.0],
                [x0, y1, 0.0],
                [x0, y0, e],
                [x1, y0, e],
                [x1, y1, e],
                [x0, y1, e],
            ];
            for p in locais {
                vertice(&mut indice, &mut posicoes, t, p);
            }
            for tri in DE_CIMA_E_DE_BAIXO {
                faces.push(([locais[tri[0]], locais[tri[1]], locais[tri[2]]], 2));
            }
        }
        // Cada lado do contorno: dois triângulos no quad de z = 0 a z = e, virados para fora (o par
        // sai invertido se o enrolamento natural aponta para dentro).
        for lado in &lados {
            let [a, b] = [lado.a, lado.b].map(|p| p.map(mm_de_um));
            let eixo = if lado.fora[0] != 0 { 0 } else { 1 };
            let (a0, b0) = ([a[0], a[1], 0.0], [b[0], b[1], 0.0]);
            let (a1, b1) = ([a[0], a[1], e], [b[0], b[1], e]);
            let fora = [lado.fora[0] as f64, lado.fora[1] as f64, 0.0];
            if dot(cruz(subtrair(b0, a0), subtrair(b1, a0)), fora) > 0.0 {
                faces.push(([a0, b0, b1], eixo));
                faces.push(([a0, b1, a1], eixo));
            } else {
                faces.push(([a0, a1, b1], eixo));
                faces.push(([a0, b1, b0], eixo));
            }
        }
        let mut triangulos: Vec<[u32; 3]> = Vec::with_capacity(faces.len());
        let mut uvs: Vec<[[f32; 2]; 3]> = Vec::with_capacity(faces.len());
        for (locais, eixo) in faces {
            triangulos.push(locais.map(|p| vertice(&mut indice, &mut posicoes, t, p)));
            uvs.push(locais.map(|p| uv_da_face(p, eixo, [c, l, e], veio)));
        }
        // Arestas: cada lado inteiro em cima e em baixo, e uma vertical em cada ponta de lado.
        let mut no = |p: [i64; 2], z: f64| {
            vertice(
                &mut indice,
                &mut posicoes,
                t,
                [mm_de_um(p[0]), mm_de_um(p[1]), z],
            )
        };
        let mut arestas: Vec<[u32; 2]> = Vec::new();
        let mut quinas: Vec<[i64; 2]> = Vec::new();
        for lado in &lados {
            arestas.push([no(lado.a, 0.0), no(lado.b, 0.0)]);
            arestas.push([no(lado.a, e), no(lado.b, e)]);
            quinas.extend([lado.a, lado.b]);
        }
        quinas.sort_unstable();
        quinas.dedup();
        for q in quinas {
            arestas.push([no(q, 0.0), no(q, e)]);
        }
        MalhaMundo {
            cores: vec![cor; triangulos.len()],
            aparencias: Vec::new(),
            uvs,
            posicoes,
            triangulos,
            arestas,
        }
    }

    /// Malha de uma parede com vãos: a caixa de [`caixa_orientada_veio`](Self::caixa_orientada_veio)
    /// (x = comprimento, y = espessura, z = altura) menos os retângulos `vaos` (`[x0, x1, z0, z1]` em
    /// mm, no plano da parede), que furam a espessura inteira. Sem vão, é a própria caixa.
    ///
    /// Com vãos, a malha é a **casca** da matéria (R1, R8). Cada faixa entre duas linhas de x dos vãos
    /// tem os trechos de matéria entre os vãos que a cobrem (`trechos_de_materia`). Cada trecho dá as
    /// duas faces largas (y = 0 e y = l), a de cima e a de baixo. Cada lado de trecho que encosta em
    /// vão ou no fim da parede dá a lateral (`subtrair_intervalos` nas linhas de x). Não há face entre
    /// dois trechos de matéria, e o número de triângulos cresce com o de vãos, não com o produto das
    /// linhas. O UV sai no sistema da parede **inteira** (como a caixa), então o veio segue pelos
    /// trechos. As arestas são a fronteira da casca: os lados de trecho (ver `juntar_lados`).
    /// Sem comprimento e espessura positivos (ou com NaN), a malha sai vazia, sem pânico.
    ///
    /// As faces largas de uma faixa são trianguladas em zigue-zague entre as suas duas linhas de x, com
    /// os z dessas linhas (as faixas vizinhas incluídas). Assim não há vértice T: a casca é malha
    /// fechada, cada aresta de triângulo é de exatamente dois (S1).
    pub fn caixa_com_vaos_veio(
        t: &Transformacao,
        c: f64,
        l: f64,
        e: f64,
        vaos: &[[f64; 4]],
        cor: [u8; 4],
        veio: EixoLocal,
    ) -> Self {
        if vaos.is_empty() {
            return Self::caixa_orientada_veio(t, c, l, e, cor, veio);
        }
        // Sem comprimento nem espessura positivos (ou NaN), não há parede: malha vazia. Sem esta guarda, o
        // `clamp` dos vãos entra em pânico quando o limite fica abaixo do mínimo (S7).
        if !(c > 0.0 && e > 0.0) {
            return Self::default();
        }
        // Em micrômetros inteiros, para que as linhas da grade batam exatamente com as bordas dos vãos.
        let (c_um, e_um) = (um_de_mm(c), um_de_mm(e));
        let vaos_um: Vec<[i64; 4]> = vaos
            .iter()
            .map(|v| {
                [
                    um_de_mm(v[0].clamp(0.0, c)),
                    um_de_mm(v[1].clamp(0.0, c)),
                    um_de_mm(v[2].clamp(0.0, e)),
                    um_de_mm(v[3].clamp(0.0, e)),
                ]
            })
            .collect();
        let mut xs = vec![0, c_um];
        for v in &vaos_um {
            xs.extend([v[0], v[1]]);
        }
        xs.sort_unstable();
        xs.dedup();
        let trechos: Vec<Vec<[i64; 2]>> = xs
            .windows(2)
            .map(|w| trechos_de_materia(&vaos_um, w[0], w[1], e_um))
            .collect();
        // Os z de cada linha de x (`xs[k]`): os trechos das duas faixas que ela separa. As faces largas de
        // uma faixa são trianguladas entre as duas linhas com esses z (S1): a aresta de uma faixa e a da
        // vizinha ficam com os mesmos vértices, e a casca fecha.
        let n = xs.len() - 1;
        let z_da_linha: Vec<Vec<i64>> = (0..=n)
            .map(|k| {
                let mut zs: Vec<i64> = [k.checked_sub(1), (k < n).then_some(k)]
                    .into_iter()
                    .flatten()
                    .flat_map(|j| trechos[j].iter().flat_map(|&[s0, s1]| [s0, s1]))
                    .collect();
                zs.sort_unstable();
                zs.dedup();
                zs
            })
            .collect();
        let mut casca = Casca::novo(t, [c, l, e], veio);
        let mut lados_z: Vec<(i64, i64, i64)> = Vec::new();
        let mut lados_x: Vec<(i64, i64, i64)> = Vec::new();
        for (i, faixa) in trechos.iter().enumerate() {
            let (a, b) = (mm_de_um(xs[i]), mm_de_um(xs[i + 1]));
            for &[s0, s1] in faixa {
                let (z0, z1) = (mm_de_um(s0), mm_de_um(s1));
                let coluna = |k: usize, y: f64| -> Vec<V3> {
                    z_da_borda(&z_da_linha[k], s0, s1)
                        .into_iter()
                        .map(|z| [mm_de_um(xs[k]), y, mm_de_um(z)])
                        .collect()
                };
                for (y, fora) in [(0.0, [0.0, -1.0, 0.0]), (l, [0.0, 1.0, 0.0])] {
                    casca.faixa_entre_colunas(&coluna(i, y), &coluna(i + 1, y), fora, 1);
                }
                casca.quad(
                    [[a, 0.0, z0], [b, 0.0, z0], [b, l, z0], [a, l, z0]],
                    [0.0, 0.0, -1.0],
                    2,
                );
                casca.quad(
                    [[a, 0.0, z1], [b, 0.0, z1], [b, l, z1], [a, l, z1]],
                    [0.0, 0.0, 1.0],
                    2,
                );
                lados_z.extend([(s0, xs[i], xs[i + 1]), (s1, xs[i], xs[i + 1])]);
            }
        }
        // Laterais: em cada linha de x, a matéria só de um lado (um trecho sem o do outro lado) dá a
        // face, virada para o lado sem matéria.
        for k in 0..=n {
            let esquerda: &[[i64; 2]] = if k > 0 { &trechos[k - 1] } else { &[] };
            let direita: &[[i64; 2]] = if k < n { &trechos[k] } else { &[] };
            let x = mm_de_um(xs[k]);
            for [s0, s1] in subtrair_intervalos(esquerda, direita) {
                let (z0, z1) = (mm_de_um(s0), mm_de_um(s1));
                casca.quad(
                    [[x, 0.0, z0], [x, l, z0], [x, l, z1], [x, 0.0, z1]],
                    [1.0, 0.0, 0.0],
                    0,
                );
                lados_x.push((xs[k], s0, s1));
            }
            for [s0, s1] in subtrair_intervalos(direita, esquerda) {
                let (z0, z1) = (mm_de_um(s0), mm_de_um(s1));
                casca.quad(
                    [[x, 0.0, z0], [x, 0.0, z1], [x, l, z1], [x, l, z0]],
                    [-1.0, 0.0, 0.0],
                    0,
                );
                lados_x.push((xs[k], s0, s1));
            }
        }
        // Arestas: a fronteira da casca, em y = 0 e y = l, e uma quina em cada ponta de lado. Os lados
        // seguidos na mesma linha viram um lado só.
        let mut arestas: Vec<[u32; 2]> = Vec::new();
        let mut quinas: BTreeSet<[i64; 2]> = BTreeSet::new();
        for (z, a, b) in juntar_lados(lados_z) {
            for y in [0.0, l] {
                let ia = casca.vertice([mm_de_um(a), y, mm_de_um(z)]);
                let ib = casca.vertice([mm_de_um(b), y, mm_de_um(z)]);
                arestas.push([ia, ib]);
            }
            quinas.extend([[a, z], [b, z]]);
        }
        for (x, a, b) in juntar_lados(lados_x) {
            for y in [0.0, l] {
                let ia = casca.vertice([mm_de_um(x), y, mm_de_um(a)]);
                let ib = casca.vertice([mm_de_um(x), y, mm_de_um(b)]);
                arestas.push([ia, ib]);
            }
            quinas.extend([[x, a], [x, b]]);
        }
        for [x, z] in quinas {
            let ia = casca.vertice([mm_de_um(x), 0.0, mm_de_um(z)]);
            let ib = casca.vertice([mm_de_um(x), l, mm_de_um(z)]);
            arestas.push([ia, ib]);
        }
        arestas.sort_unstable_by_key(|a| (a[0].min(a[1]), a[0].max(a[1])));
        arestas.dedup_by_key(|a| (a[0].min(a[1]), a[0].max(a[1])));
        let (posicoes, triangulos, uvs) = casca.em_partes();
        MalhaMundo {
            cores: vec![cor; triangulos.len()],
            aparencias: Vec::new(),
            uvs,
            posicoes,
            triangulos,
            arestas,
        }
    }

    /// Malha de uma chapa **com chanfro** (canto diagonal), por partes poligonais `poligonos` (convexas
    /// e anti-horárias, em µm no sistema local da chapa, como
    /// [`modelo::Chapa::partes_poligonais`]). Cada parte dá a face de cima e a de baixo (leque sobre
    /// a parte, que é convexa). As faces laterais são os trechos do contorno do conjunto, com a
    /// normal para fora da matéria.
    ///
    /// A junção entre partes pode não coincidir (uma aresta de parte é maior que a da vizinha): por
    /// isso cada aresta é cortada nos vértices das outras partes que caem sobre ela
    /// ([`com_vertices_das_outras`]), e um trecho só é contorno se não tem outra parte do outro lado.
    /// Assim a junção não tem face interna. Devolve a malha e os lados do contorno, para a aparência
    /// das bordas e da fita.
    fn caixa_de_poligonos_veio(
        t: &Transformacao,
        c: f64,
        l: f64,
        e: f64,
        poligonos: &[Vec<[i64; 2]>],
        cor: [u8; 4],
        veio: EixoLocal,
    ) -> (Self, Vec<LadoPoligonal>) {
        let (c_um, l_um) = (um_de_mm(c), um_de_mm(l));
        let refinadas: Vec<Vec<[i64; 2]>> = (0..poligonos.len())
            .map(|i| com_vertices_das_outras(i, poligonos))
            .collect();
        // Cima (z = e, normal +z) e baixo (z = 0, normal −z): leque em cada parte refinada.
        let mut faces: Vec<([V3; 3], usize)> = Vec::new();
        for r in &refinadas {
            for k in 1..r.len() - 1 {
                faces.push((
                    [
                        sobre_plano(r[0], e),
                        sobre_plano(r[k], e),
                        sobre_plano(r[k + 1], e),
                    ],
                    2,
                ));
                faces.push((
                    [
                        sobre_plano(r[0], 0.0),
                        sobre_plano(r[k + 1], 0.0),
                        sobre_plano(r[k], 0.0),
                    ],
                    2,
                ));
            }
        }
        // Trechos do contorno: cada aresta de parte refinada que não tem outra parte do outro lado.
        // A normal "para fora" de uma parte anti-horária é a da direita de quem anda de a para b.
        let mut contorno: Vec<([i64; 2], [i64; 2], [f64; 2])> = Vec::new();
        for (i, r) in refinadas.iter().enumerate() {
            for k in 0..r.len() {
                let (a, b) = (r[k], r[(k + 1) % r.len()]);
                let (dx, dy) = ((b[0] - a[0]) as f64, (b[1] - a[1]) as f64);
                let tam = dx.hypot(dy);
                let fora = [dy / tam, -dx / tam];
                let meio = [(a[0] + b[0]) as f64 / 2.0, (a[1] + b[1]) as f64 / 2.0];
                let um_pouco_fora = [
                    meio[0] + fora[0] * DISTANCIA_DE_TESTE_UM,
                    meio[1] + fora[1] * DISTANCIA_DE_TESTE_UM,
                ];
                let coberto = poligonos
                    .iter()
                    .enumerate()
                    .any(|(j, q)| j != i && dentro_do_poligono(um_pouco_fora, q));
                if !coberto {
                    contorno.push((a, b, fora));
                }
            }
        }
        let base = faces.len();
        for (a, b, fora) in &contorno {
            let (a0, b0) = (sobre_plano(*a, 0.0), sobre_plano(*b, 0.0));
            let (a1, b1) = (sobre_plano(*a, e), sobre_plano(*b, e));
            let eixo = if fora[0].abs() >= fora[1].abs() { 0 } else { 1 };
            if dot(
                cruz(subtrair(b0, a0), subtrair(b1, a0)),
                [fora[0], fora[1], 0.0],
            ) > 0.0
            {
                faces.push(([a0, b0, b1], eixo));
                faces.push(([a0, b1, a1], eixo));
            } else {
                faces.push(([a0, a1, b1], eixo));
                faces.push(([a0, b1, b0], eixo));
            }
        }
        let mut posicoes: Vec<V3> = Vec::new();
        let mut indice: HashMap<[u64; 3], u32> = HashMap::new();
        let mut triangulos: Vec<[u32; 3]> = Vec::with_capacity(faces.len());
        let mut uvs: Vec<[[f32; 2]; 3]> = Vec::with_capacity(faces.len());
        for (locais, eixo) in &faces {
            triangulos.push(locais.map(|p| vertice(&mut indice, &mut posicoes, t, p)));
            uvs.push(locais.map(|p| uv_da_face(p, *eixo, [c, l, e], veio)));
        }
        // Arestas: cada trecho do contorno em cima e em baixo, e uma vertical em cada quina.
        let mut arestas: Vec<[u32; 2]> = Vec::new();
        for (a, b, _) in &contorno {
            let pontos = [
                vertice(&mut indice, &mut posicoes, t, sobre_plano(*a, 0.0)),
                vertice(&mut indice, &mut posicoes, t, sobre_plano(*b, 0.0)),
                vertice(&mut indice, &mut posicoes, t, sobre_plano(*a, e)),
                vertice(&mut indice, &mut posicoes, t, sobre_plano(*b, e)),
            ];
            arestas.push([pontos[0], pontos[1]]);
            arestas.push([pontos[2], pontos[3]]);
        }
        for q in quinas_do_contorno(&contorno) {
            arestas.push([
                vertice(&mut indice, &mut posicoes, t, sobre_plano(q, 0.0)),
                vertice(&mut indice, &mut posicoes, t, sobre_plano(q, e)),
            ]);
        }
        let lados = contorno
            .iter()
            .enumerate()
            .map(|(j, (a, b, _))| LadoPoligonal {
                a: *a,
                b: *b,
                triangulos: [base + 2 * j, base + 2 * j + 1],
                borda: borda_do_trecho(*a, *b, c_um, l_um),
            })
            .collect();
        let malha = MalhaMundo {
            cores: vec![cor; triangulos.len()],
            aparencias: Vec::new(),
            uvs,
            posicoes,
            triangulos,
            arestas,
        };
        (malha, lados)
    }

    /// Os triângulos (índices em [`triangulos`](Self::triangulos)) das faces de uma malha de
    /// [`caixa_de_partes_veio`](Self::caixa_de_partes_veio) que ficam **sobre a borda** `borda` da
    /// chapa: os dois triângulos de cada lado do contorno que está sobre essa borda. As faces de
    /// recorte e as de cima e de baixo não entram.
    fn triangulos_da_borda_nas_partes(
        partes: &[[f64; 4]],
        c: f64,
        l: f64,
        borda: modelo::usinagem::Borda,
    ) -> Vec<usize> {
        let lados = lados_de_partes(&partes_em_um(partes), um_de_mm(c), um_de_mm(l));
        // Os quatro triângulos de cada parte vêm antes; cada lado do contorno tem dois.
        let base = 4 * partes.len();
        lados
            .iter()
            .enumerate()
            .filter(|(_, lado)| lado.borda == Some(borda))
            .flat_map(|(k, _)| [base + 2 * k, base + 2 * k + 1])
            .collect()
    }

    /// Índice do par de triângulos de uma caixa de [`caixa_orientada`](Self::caixa_orientada)
    /// que forma a face da borda `borda` (`C1`: y = 0, `C2`: y = l, `L1`: x = 0, `L2`: x = c).
    pub const fn triangulos_da_borda(borda: modelo::usinagem::Borda) -> [usize; 2] {
        use modelo::usinagem::Borda;
        match borda {
            Borda::C1 => [4, 5],
            Borda::C2 => [6, 7],
            Borda::L1 => [8, 9],
            Borda::L2 => [10, 11],
        }
    }

    /// O UV de cada canto do triângulo `i`: o da malha ou, sem UV, a projeção por caixa com as
    /// posições relativas a `origem`.
    pub fn uv_do_triangulo(&self, i: usize, origem: V3) -> [[f32; 2]; 3] {
        match self.uvs.get(i) {
            Some(uv) => *uv,
            None => projecao_por_caixa(
                self.vertices_do_triangulo(i),
                self.normal_do_triangulo(i),
                origem,
            ),
        }
    }

    /// A mesma malha com `(du, dv)` mm somados ao UV de todos os triângulos que têm UV próprio:
    /// peças iguais (as portas de um armário) deixam de mostrar o mesmo trecho da textura.
    pub fn com_deslocamento_de_uv(mut self, du: f32, dv: f32) -> Self {
        for tri in &mut self.uvs {
            for uv in tri.iter_mut() {
                uv[0] += du;
                uv[1] += dv;
            }
        }
        self
    }

    /// A mesma malha com todos os triângulos na aparência `id`.
    pub fn com_aparencia(mut self, id: IdAparencia) -> Self {
        self.aparencias = vec![id; self.triangulos.len()];
        self
    }

    /// A aparência do triângulo `i` (0 se a malha não guarda aparências).
    pub fn aparencia_do_triangulo(&self, i: usize) -> IdAparencia {
        self.aparencias.get(i).copied().unwrap_or(0)
    }

    /// Solda os vértices de uma "sopa" de triângulos (tolerância de 1/1000 mm) e acha as
    /// arestas: as de contorno (uma só face), as de junção de três ou mais faces e as quinas
    /// com mais de [`ANGULO_ARESTA_GRAUS`]. Triângulos degenerados são ignorados.
    ///
    /// O sentido do enrolamento dos triângulos não importa para as arestas (a comparação usa
    /// o valor absoluto do cosseno); uma dobra de mais de 150° passa por "plana".
    pub fn de_sopa(sopa: impl IntoIterator<Item = ([V3; 3], [u8; 4])>) -> Self {
        Self::de_sopa_com_aparencia(sopa.into_iter().map(|(t, c)| (t, c, 0)))
    }

    /// Como [`de_sopa`](Self::de_sopa), com a aparência de cada triângulo. Se nenhum triângulo
    /// tem aparência (tudo 0), a malha não guarda a lista.
    pub fn de_sopa_com_aparencia(
        sopa: impl IntoIterator<Item = ([V3; 3], [u8; 4], IdAparencia)>,
    ) -> Self {
        Self::de_sopa_com_uvs(sopa.into_iter().map(|(t, c, a)| (t, c, a, None)))
    }

    /// Como [`de_sopa_com_aparencia`](Self::de_sopa_com_aparencia), com as coordenadas de textura de
    /// cada triângulo (`None` = sem UV). Se algum triângulo tem UV, a malha guarda [`uvs`](Self::uvs)
    /// para todos (os sem UV levam zeros: a aparência deles não é texturizada).
    pub fn de_sopa_com_uvs(sopa: impl IntoIterator<Item = TrianguloDeSopa>) -> Self {
        let mut montador = MontadorDeMalha::default();
        for (tri, cor, aparencia, uv) in sopa {
            montador.empurrar(tri, cor, aparencia, uv);
        }
        montador.terminar()
    }

    /// Tira a folga de memória das listas (a malha montada cresceu por `push`): a capacidade de cada
    /// vetor passa a ser o seu comprimento. O conteúdo não muda.
    fn enxugar(&mut self) {
        let MalhaMundo {
            posicoes,
            triangulos,
            cores,
            aparencias,
            uvs,
            arestas,
        } = self;
        posicoes.shrink_to_fit();
        triangulos.shrink_to_fit();
        cores.shrink_to_fit();
        aparencias.shrink_to_fit();
        uvs.shrink_to_fit();
        arestas.shrink_to_fit();
    }

    pub fn caixa(&self) -> Caixa3 {
        Caixa3::de_pontos(self.posicoes.iter().copied())
    }

    /// Os três vértices de um triângulo.
    pub fn vertices_do_triangulo(&self, i: usize) -> [V3; 3] {
        let t = self.triangulos[i];
        [
            self.posicoes[t[0] as usize],
            self.posicoes[t[1] as usize],
            self.posicoes[t[2] as usize],
        ]
    }

    /// Normal unitária do triângulo (pelo enrolamento).
    pub fn normal_do_triangulo(&self, i: usize) -> V3 {
        let v = self.vertices_do_triangulo(i);
        normalizar(cruz(subtrair(v[1], v[0]), subtrair(v[2], v[0])))
    }
}

/// Os triângulos de uma face larga da parede (a de trás, `sinal` = -1.0, normal -`espessura`; a da
/// frente, 1.0, normal +`espessura`), pela normal no mundo. `espessura` é o eixo da espessura da parede
/// no mundo (a normal da parede, com z = 0).
fn triangulos_da_face_larga(malha: &MalhaMundo, espessura: V3, sinal: f64) -> Vec<usize> {
    (0..malha.triangulos.len())
        .filter(|i| dot(malha.normal_do_triangulo(*i), espessura) * sinal > 0.5)
        .collect()
}

/// Para que lado do trecho fica a frente (a bancada avança por ali). Sem frente, é `MenosY`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LadoDaFrente {
    MenosX,
    MaisX,
    MenosY,
    MaisY,
}

/// O lado da frente de um trecho: a frente (a caixa das frentes) é a parte mais fina do trecho no
/// plano; o lado é o do centro dela em relação ao centro do trecho (com as frentes).
fn lado_da_frente(caixa: &Caixa3, frentes: Option<&Caixa3>) -> LadoDaFrente {
    let Some(f) = frentes.filter(|f| !f.e_vazia()) else {
        return LadoDaFrente::MenosY;
    };
    let eixo = if f.max[0] - f.min[0] <= f.max[1] - f.min[1] {
        0
    } else {
        1
    };
    let deslocamento = (f.min[eixo] + f.max[eixo]) - (caixa.min[eixo] + caixa.max[eixo]);
    match (eixo, deslocamento >= 0.0) {
        (0, false) => LadoDaFrente::MenosX,
        (0, true) => LadoDaFrente::MaisX,
        (_, false) => LadoDaFrente::MenosY,
        (_, true) => LadoDaFrente::MaisY,
    }
}

/// O retângulo `r` (`[x0, x1, y0, y1]`) menos as placas `postas`, em retângulos sem sobreposição.
fn subtrair_de_placas(r: [f64; 4], postas: &[[f64; 4]]) -> Vec<[f64; 4]> {
    let mut restos = vec![r];
    for p in postas {
        restos = restos
            .iter()
            .flat_map(|q| subtrair_retangulo(*q, *p))
            .collect();
    }
    restos
}

/// `r` menos `p` (retângulos alinhados aos eixos), em até quatro retângulos disjuntos.
fn subtrair_retangulo(r: [f64; 4], p: [f64; 4]) -> Vec<[f64; 4]> {
    let (ix0, ix1) = (r[0].max(p[0]), r[1].min(p[1]));
    let (iy0, iy1) = (r[2].max(p[2]), r[3].min(p[3]));
    if ix0 >= ix1 || iy0 >= iy1 {
        return vec![r];
    }
    let mut sobra = Vec::new();
    if r[0] < ix0 {
        sobra.push([r[0], ix0, r[2], r[3]]);
    }
    if ix1 < r[1] {
        sobra.push([ix1, r[1], r[2], r[3]]);
    }
    if r[2] < iy0 {
        sobra.push([ix0, ix1, r[2], iy0]);
    }
    if iy1 < r[3] {
        sobra.push([ix0, ix1, iy1, r[3]]);
    }
    sobra
}

/// O índice do vértice de posição local `local` (no sistema da chapa) em `posicoes`, criando-o
/// com `t` se ainda não existe. Vértices de mesma posição local são o mesmo vértice.
fn vertice(
    indice: &mut HashMap<[u64; 3], u32>,
    posicoes: &mut Vec<V3>,
    t: &Transformacao,
    local: V3,
) -> u32 {
    // `+ 0.0` troca -0.0 por 0.0, para que a chave seja a mesma.
    let chave = local.map(|v| (v + 0.0).to_bits());
    if let Some(i) = indice.get(&chave) {
        return *i;
    }
    posicoes.push(t.aplicar(local));
    let i = (posicoes.len() - 1) as u32;
    indice.insert(chave, i);
    i
}

/// Os trechos de matéria (`[z0, z1]`, em µm, ordenados e disjuntos) de uma faixa de x `[a, b]` da
/// parede de altura `e`: o que não é vão nessa faixa.
fn trechos_de_materia(vaos: &[[i64; 4]], a: i64, b: i64, e: i64) -> Vec<[i64; 2]> {
    let mut vazios: Vec<[i64; 2]> = vaos
        .iter()
        .filter(|v| v[0] <= a && b <= v[1])
        .map(|v| [v[2], v[3]])
        .collect();
    vazios.sort_unstable();
    let mut trechos = Vec::new();
    let mut cursor = 0;
    for [z0, z1] in vazios {
        if z0 > cursor {
            trechos.push([cursor, z0]);
        }
        cursor = cursor.max(z1);
    }
    if cursor < e {
        trechos.push([cursor, e]);
    }
    trechos
}

/// Os z de uma borda de trecho `[s0, s1]` numa linha de x: as duas pontas e os z da linha (`zs_da_linha`,
/// em µm, ordenados e sem repetir) que caem dentro do trecho. Ver `Casca::faixa_entre_colunas`.
fn z_da_borda(zs_da_linha: &[i64], s0: i64, s1: i64) -> Vec<i64> {
    let mut zs = vec![s0];
    zs.extend(zs_da_linha.iter().copied().filter(|&z| s0 < z && z < s1));
    zs.push(s1);
    zs
}

/// `a` menos `b` (intervalos ordenados e disjuntos): os trechos de `a` que `b` não cobre.
fn subtrair_intervalos(a: &[[i64; 2]], b: &[[i64; 2]]) -> Vec<[i64; 2]> {
    let mut sobra = Vec::new();
    for &[a0, a1] in a {
        let mut cursor = a0;
        for &[b0, b1] in b {
            if b1 <= cursor || b0 >= a1 {
                continue;
            }
            if b0 > cursor {
                sobra.push([cursor, b0]);
            }
            cursor = cursor.max(b1);
            if cursor >= a1 {
                break;
            }
        }
        if cursor < a1 {
            sobra.push([cursor, a1]);
        }
    }
    sobra
}

/// Os vértices, os triângulos e os UVs de uma parte da casca (ver [`Casca::em_partes`]).
type PartesDaCasca = (Vec<V3>, Vec<[u32; 3]>, Vec<[[f32; 2]; 3]>);

/// O construtor da casca de uma parede com vãos: os vértices (sem repetir posição) e os triângulos, com
/// o UV da parede inteira.
struct Casca<'a> {
    t: &'a Transformacao,
    dims: [f64; 3],
    veio: EixoLocal,
    indice: HashMap<[u64; 3], u32>,
    posicoes: Vec<V3>,
    triangulos: Vec<[u32; 3]>,
    uvs: Vec<[[f32; 2]; 3]>,
}

impl<'a> Casca<'a> {
    fn novo(t: &'a Transformacao, dims: [f64; 3], veio: EixoLocal) -> Self {
        Casca {
            t,
            dims,
            veio,
            indice: HashMap::new(),
            posicoes: Vec::new(),
            triangulos: Vec::new(),
            uvs: Vec::new(),
        }
    }

    fn vertice(&mut self, local: V3) -> u32 {
        vertice(&mut self.indice, &mut self.posicoes, self.t, local)
    }

    /// Um quad de cantos `q` (em volta da face), com dois triângulos virados para `fora` (a normal da
    /// face no sistema local). `eixo` é o da normal (0 = x, 1 = y, 2 = z), para o UV.
    fn quad(&mut self, q: [V3; 4], fora: V3, eixo: usize) {
        self.triangulo([q[0], q[1], q[2]], fora, eixo);
        self.triangulo([q[0], q[2], q[3]], fora, eixo);
    }

    /// Um triângulo de cantos `locais`, virado para `fora` (a normal da face no sistema local).
    fn triangulo(&mut self, locais: [V3; 3], fora: V3, eixo: usize) {
        let normal = cruz(
            subtrair(locais[1], locais[0]),
            subtrair(locais[2], locais[0]),
        );
        let locais = if dot(normal, fora) >= 0.0 {
            locais
        } else {
            [locais[0], locais[2], locais[1]]
        };
        let indices = locais.map(|p| self.vertice(p));
        self.triangulos.push(indices);
        self.uvs
            .push(locais.map(|p| uv_da_face(p, eixo, self.dims, self.veio)));
    }

    /// Uma face larga de uma faixa, em zigue-zague entre a coluna da linha de x da esquerda (`esq`) e a
    /// da direita (`dir`), no plano `y` fixo. Cada coluna lista os vértices em z crescente, com os dois
    /// cantos do trecho nas pontas. Os triângulos só usam esses vértices, então a aresta de uma faixa e a
    /// da vizinha têm os mesmos vértices (sem vértice T, S1). `fora` é a normal da face.
    fn faixa_entre_colunas(&mut self, esq: &[V3], dir: &[V3], fora: V3, eixo: usize) {
        let (mut i, mut j) = (0, 0);
        while i + 1 < esq.len() || j + 1 < dir.len() {
            let avanca_esq = if i + 1 == esq.len() {
                false
            } else if j + 1 == dir.len() {
                true
            } else {
                esq[i + 1][2] <= dir[j + 1][2]
            };
            if avanca_esq {
                self.triangulo([esq[i], esq[i + 1], dir[j]], fora, eixo);
                i += 1;
            } else {
                self.triangulo([esq[i], dir[j + 1], dir[j]], fora, eixo);
                j += 1;
            }
        }
    }

    fn em_partes(self) -> PartesDaCasca {
        (self.posicoes, self.triangulos, self.uvs)
    }
}

/// Junta os lados (`(linha, a, b)`, em µm) que estão na mesma linha e se tocam (`b` de um é `a` do
/// outro), para que um lado inteiro seja uma aresta só.
fn juntar_lados(mut lados: Vec<(i64, i64, i64)>) -> Vec<(i64, i64, i64)> {
    lados.sort_unstable();
    let mut juntados: Vec<(i64, i64, i64)> = Vec::new();
    for (linha, a, b) in lados {
        match juntados.last_mut() {
            Some(ultimo) if ultimo.0 == linha && ultimo.2 == a => ultimo.2 = b,
            _ => juntados.push((linha, a, b)),
        }
    }
    juntados
}

/// Micrômetros inteiros de uma medida em mm. As posições das partes e da chapa são comparadas
/// nesta unidade inteira, nunca em `f64`.
fn um_de_mm(v: f64) -> i64 {
    (v * f64::from(modelo::UM_POR_MM)).round() as i64
}

/// Volta de micrômetros para mm (a mesma conta de `Medida::mm`).
fn mm_de_um(v: i64) -> f64 {
    v as f64 / f64::from(modelo::UM_POR_MM)
}

/// As partes em micrômetros inteiros.
fn partes_em_um(partes: &[[f64; 4]]) -> Vec<[i64; 4]> {
    partes.iter().map(|p| p.map(um_de_mm)).collect()
}

/// Um lado inteiro do contorno do conjunto de partes: um segmento reto, em µm no plano da chapa,
/// com a matéria de um só lado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LadoDoContorno {
    /// As pontas: `a` antes de `b` no eixo do lado (x ou y crescente).
    a: [i64; 2],
    b: [i64; 2],
    /// A normal para fora da matéria, no plano: `[±1, 0]` ou `[0, ±1]`.
    fora: [i64; 2],
    /// A borda da chapa em que o lado está (y = 0, y = l, x = 0 ou x = c), se está.
    borda: Option<modelo::usinagem::Borda>,
}

/// O índice de `x` em `v` (ordenado e sem repetição; `x` está sempre lá).
fn posicao(v: &[i64], x: i64) -> usize {
    v.binary_search(&x).unwrap_or(0)
}

/// Os trechos `[i0, i1)` de `0..n` em que `de` dá `Some(v)`, com o mesmo `v` seguido: cada sequência
/// é um lado só (dois trechos seguidos com a matéria do mesmo lado, na mesma linha, são um lado).
fn sequencias(n: usize, de: impl Fn(usize) -> Option<bool>) -> Vec<(usize, usize, bool)> {
    let mut r: Vec<(usize, usize, bool)> = Vec::new();
    for i in 0..n {
        let Some(v) = de(i) else {
            continue;
        };
        match r.last_mut() {
            Some(ultimo) if ultimo.1 == i && ultimo.2 == v => ultimo.1 = i + 1,
            _ => r.push((i, i + 1, v)),
        }
    }
    r
}

/// Os lados inteiros do contorno do conjunto de `partes` (em µm; a chapa é `c × l`). A grade tem
/// as bordas da chapa e de cada parte: célula (i, j) = `[xs[i], xs[i+1]] × [ys[j], ys[j+1]]`. Um
/// trecho de grade é contorno se uma das células a seu lado está coberta e a outra não; trechos
/// seguidos da mesma linha, com a matéria do mesmo lado, viram um lado só. A junção entre duas
/// partes não é lado.
fn lados_de_partes(partes: &[[i64; 4]], c: i64, l: i64) -> Vec<LadoDoContorno> {
    let mut xs = vec![0, c];
    let mut ys = vec![0, l];
    for [x0, x1, y0, y1] in partes.iter().copied() {
        xs.extend([x0, x1]);
        ys.extend([y0, y1]);
    }
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    if xs.len() < 2 || ys.len() < 2 {
        return Vec::new();
    }
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    let mut coberta = vec![vec![false; ny]; nx];
    for [x0, x1, y0, y1] in partes.iter().copied() {
        let (i0, i1) = (posicao(&xs, x0), posicao(&xs, x1));
        let (j0, j1) = (posicao(&ys, y0), posicao(&ys, y1));
        for coluna in &mut coberta[i0..i1] {
            for celula in &mut coluna[j0..j1] {
                *celula = true;
            }
        }
    }
    // Célula fora da grade ou não coberta = false.
    let celula = |i: usize, j: usize| {
        coberta
            .get(i)
            .and_then(|col| col.get(j))
            .copied()
            .unwrap_or(false)
    };
    // Trecho horizontal i da linha j (y = ys[j], de xs[i] a xs[i+1]); vertical i da coluna j.
    let horizontal = |i: usize, j: usize| (j > 0 && celula(i, j - 1)) != celula(i, j);
    let vertical = |i: usize, j: usize| (i > 0 && celula(i - 1, j)) != celula(i, j);

    let mut lados = Vec::new();
    for (j, &y) in ys.iter().enumerate() {
        // `de_cima`: a matéria está acima da linha (a normal aponta para baixo).
        for (i0, i1, de_cima) in sequencias(nx, |i| horizontal(i, j).then(|| celula(i, j))) {
            let borda = if y == 0 {
                Some(modelo::usinagem::Borda::C1)
            } else if y == l {
                Some(modelo::usinagem::Borda::C2)
            } else {
                None
            };
            lados.push(LadoDoContorno {
                a: [xs[i0], y],
                b: [xs[i1], y],
                fora: [0, if de_cima { -1 } else { 1 }],
                borda,
            });
        }
    }
    for (i, &x) in xs.iter().enumerate() {
        // `da_direita`: a matéria está à direita da coluna (a normal aponta para a esquerda).
        for (j0, j1, da_direita) in sequencias(ny, |j| vertical(i, j).then(|| celula(i, j))) {
            let borda = if x == 0 {
                Some(modelo::usinagem::Borda::L1)
            } else if x == c {
                Some(modelo::usinagem::Borda::L2)
            } else {
                None
            };
            lados.push(LadoDoContorno {
                a: [x, ys[j0]],
                b: [x, ys[j1]],
                fora: [if da_direita { -1 } else { 1 }, 0],
                borda,
            });
        }
    }
    lados
}

/// Distância (em µm) em que se testa se um trecho de contorno tem outra parte do outro lado: o
/// ponto de teste fica esse tanto para fora do trecho.
const DISTANCIA_DE_TESTE_UM: f64 = 0.01;

/// Um trecho do contorno de uma malha de [`MalhaMundo::caixa_de_poligonos_veio`]: `a`-`b` em µm
/// no plano da chapa, os dois triângulos da face lateral e a borda da chapa em que ele está (se
/// está).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LadoPoligonal {
    a: [i64; 2],
    b: [i64; 2],
    triangulos: [usize; 2],
    borda: Option<modelo::usinagem::Borda>,
}

/// O ponto `p` (µm) em `z`, no sistema local da chapa.
fn sobre_plano(p: [i64; 2], z: f64) -> V3 {
    [mm_de_um(p[0]), mm_de_um(p[1]), z]
}

/// Produto vetorial de `b - a` por `c - a` em µm² (sem estouro).
fn cruz_um(a: [i64; 2], b: [i64; 2], c: [i64; 2]) -> i128 {
    let (ax, ay) = (i128::from(a[0]), i128::from(a[1]));
    (i128::from(b[0]) - ax) * (i128::from(c[1]) - ay)
        - (i128::from(b[1]) - ay) * (i128::from(c[0]) - ax)
}

/// Se `v` está no trecho fechado de `a` a `b` (em µm, exato).
fn sobre_o_trecho(v: [i64; 2], a: [i64; 2], b: [i64; 2]) -> bool {
    if cruz_um(a, b, v) != 0 {
        return false;
    }
    let (dx, dy) = (
        i128::from(b[0]) - i128::from(a[0]),
        i128::from(b[1]) - i128::from(a[1]),
    );
    let t = (i128::from(v[0]) - i128::from(a[0])) * dx + (i128::from(v[1]) - i128::from(a[1])) * dy;
    0 <= t && t <= dx * dx + dy * dy
}

/// Como [`sobre_o_trecho`], com folga de 2 µm: a ponta de um lado na junção de duas partes é uma
/// interseção arredondada ao µm e quase nunca cai exatamente sobre a aresta do recorte (revisão do
/// PR 74). Distância à reta até 2 µm e projeção dentro do trecho com a mesma folga.
fn sobre_o_trecho_com_folga(v: [i64; 2], a: [i64; 2], b: [i64; 2]) -> bool {
    const FOLGA_UM: i128 = 2;
    let (dx, dy) = (
        i128::from(b[0]) - i128::from(a[0]),
        i128::from(b[1]) - i128::from(a[1]),
    );
    let quadrado = dx * dx + dy * dy;
    if quadrado == 0 {
        return false;
    }
    let cruz = cruz_um(a, b, v);
    if cruz * cruz > FOLGA_UM * FOLGA_UM * quadrado {
        return false;
    }
    let t = (i128::from(v[0]) - i128::from(a[0])) * dx + (i128::from(v[1]) - i128::from(a[1])) * dy;
    // t / |ab| é a projeção em µm: aceita até FOLGA_UM antes de `a` e depois de `b`.
    let raiz = (quadrado as f64).sqrt();
    let folga = FOLGA_UM as f64 * raiz;
    (t as f64) >= -folga && (t as f64) <= quadrado as f64 + folga
}

/// As partes do polígono `i` com os vértices das outras partes que caem **sobre** as suas arestas,
/// inseridos na ordem da aresta: a junção fica com os mesmos vértices dos dois lados.
fn com_vertices_das_outras(i: usize, poligonos: &[Vec<[i64; 2]>]) -> Vec<[i64; 2]> {
    let p = &poligonos[i];
    let n = p.len();
    let mut saida = Vec::new();
    for k in 0..n {
        let (a, b) = (p[k], p[(k + 1) % n]);
        saida.push(a);
        let mut sobre: Vec<[i64; 2]> = poligonos
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .flat_map(|(_, q)| q.iter().copied())
            .filter(|v| *v != a && *v != b && sobre_o_trecho(*v, a, b))
            .collect();
        // Na ordem de a para b (produto escalar com `b - a`).
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        sobre.sort_by_key(|v| {
            i128::from(v[0] - a[0]) * i128::from(dx) + i128::from(v[1] - a[1]) * i128::from(dy)
        });
        sobre.dedup();
        saida.extend(sobre);
    }
    saida
}

/// Se `p` (µm) está dentro, estritamente, do polígono convexo anti-horário `q`.
fn dentro_do_poligono(p: [f64; 2], q: &[[i64; 2]]) -> bool {
    let n = q.len();
    (0..n).all(|k| {
        let (a, b) = (q[k], q[(k + 1) % n]);
        let (ax, ay) = (a[0] as f64, a[1] as f64);
        let (bx, by) = (b[0] as f64, b[1] as f64);
        (bx - ax) * (p[1] - ay) - (by - ay) * (p[0] - ax) > 0.0
    })
}

/// A borda da chapa em que fica o trecho `a`-`b` (µm), se fica: y = 0 (C1), y = l (C2), x = 0
/// (L1) ou x = c (L2).
fn borda_do_trecho(a: [i64; 2], b: [i64; 2], c: i64, l: i64) -> Option<modelo::usinagem::Borda> {
    use modelo::usinagem::Borda;
    if a[1] == b[1] {
        if a[1] == 0 {
            return Some(Borda::C1);
        }
        if a[1] == l {
            return Some(Borda::C2);
        }
    }
    if a[0] == b[0] {
        if a[0] == 0 {
            return Some(Borda::L1);
        }
        if a[0] == c {
            return Some(Borda::L2);
        }
    }
    None
}

/// As pontas de cada trecho do contorno onde o contorno vira: os vértices que não ficam no meio de
/// um trecho reto (dois trechos colineares opostos). Ordenados.
fn quinas_do_contorno(contorno: &[([i64; 2], [i64; 2], [f64; 2])]) -> Vec<[i64; 2]> {
    let mut vizinhos: HashMap<[i64; 2], Vec<[i64; 2]>> = HashMap::new();
    for (a, b, _) in contorno {
        vizinhos.entry(*a).or_default().push(*b);
        vizinhos.entry(*b).or_default().push(*a);
    }
    let mut quinas: Vec<[i64; 2]> = vizinhos
        .into_iter()
        .filter(|(p, v)| !(v.len() == 2 && cruz_um(*p, v[0], v[1]) == 0))
        .map(|(p, _)| p)
        .collect();
    quinas.sort_unstable();
    quinas
}

/// As partes retangulares como polígonos de quatro cantos, anti-horários (para comparar com
/// [`modelo::Chapa::partes_poligonais`]).
fn retangulos_como_poligonos(partes: &[[Medida; 4]]) -> Vec<Vec<modelo::Ponto2>> {
    partes
        .iter()
        .map(|&[x0, x1, y0, y1]| {
            vec![
                modelo::Ponto2::novo(x0, y0),
                modelo::Ponto2::novo(x1, y0),
                modelo::Ponto2::novo(x1, y1),
                modelo::Ponto2::novo(x0, y1),
            ]
        })
        .collect()
}

fn arestas_de(triangulos: &[[u32; 3]], normais: &[V3]) -> Vec<[u32; 2]> {
    let limite = ANGULO_ARESTA_GRAUS.to_radians().cos();
    // aresta -> (quantas faces, normal da primeira, é quina?)
    let mut mapa: HashMap<(u32, u32), (u32, V3, bool)> = HashMap::new();
    for (t, n) in triangulos.iter().zip(normais) {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let chave = (a.min(b), a.max(b));
            let e = mapa.entry(chave).or_insert((0, *n, false));
            if e.0 > 0 && dot(e.1, *n).abs() < limite {
                e.2 = true;
            }
            e.0 += 1;
        }
    }
    let mut r: Vec<[u32; 2]> = mapa
        .into_iter()
        .filter(|(_, (n, _, quina))| *n != 2 || *quina)
        .map(|((a, b), _)| [a, b])
        .collect();
    r.sort_unstable();
    r
}

/// Índice de uma malha-base compartilhada em [`CenaVista::malhas_base`] (instanciamento GPU).
pub type IdMalhaBase = u32;

/// Referência de instância de uma decoração à sua malha-base em [`CenaVista::malhas_base`].
///
/// Quando presente em [`ObjetoVista::instancia`] e duas ou mais decorações ativas apontam para a
/// mesma `base`, o renderizador GPU sobe a malha-base uma única vez e desenha todas as cópias por
/// instanciamento (uma matriz por cópia). Chapas de móveis nunca usam instanciamento.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InstanciaDeMalha {
    /// Índice em [`CenaVista::malhas_base`].
    pub base: IdMalhaBase,
    /// Transformação rígida do espaço local da malha-base para o mundo (mm).
    pub transformacao: Transformacao,
}

/// Uma peça (um nó do arquivo) de uma decoração importada: o nome e os triângulos dela na malha do objeto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PecaDoObjeto {
    /// O nome do nó ou, se ele não tem, o do primeiro pai com nome. Vazio se nenhum tem.
    pub nome: String,
    pub triangulos: Range<u32>,
}

/// Um objeto selecionável da cena.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjetoVista {
    /// Id numérico (a partir de 1) = cor na imagem de id.
    pub id: u32,
    pub referencia: ReferenciaObjeto,
    pub nome: String,
    pub malha: MalhaMundo,
    pub caixa: Caixa3,
    /// Grupo e tipo para os passes da IA; `None` = a regra padrão pela [`ReferenciaObjeto`] (uma
    /// chapa é uma peça de móvel, uma decoração é uma decoração de grupo próprio).
    pub papel: Option<PapelIa>,
    /// Medidas **reais** da peça, em mm, no sistema local dela: chapa = `[comprimento, largura,
    /// espessura]`. `None` = só vale a caixa do mundo ([`caixa`](Self::caixa)).
    pub dimensoes_mm: Option<[f64; 3]>,
    /// A chapa que "carrega" o objeto, quando ele se move ou se oculta junto com ela (o puxador e
    /// o desenho da dobradiça com a porta, o da corrediça com a lateral da gaveta; ver
    /// [`CenaVista::acrescentar_ferragens_desenhadas`]). `None` nos outros objetos. Campo próprio,
    /// e não um mapa na cena, porque o `filtrada` copia os objetos com o campo sem renumerar nada.
    pub portadora: Option<Id<Chapa>>,
    /// Malha-base e transformação local → mundo quando o objeto é uma decoração que pode ser
    /// instanciada na GPU. `None` para chapas, ferragens ou objetos sem malha-base compartilhada.
    /// A regra das cópias está em [`CenaVista::malhas_base`].
    pub instancia: Option<InstanciaDeMalha>,
    /// As arestas soltas da malha (pares de índices em `malha.posicoes`), só de modelo livre: a linha sem face que
    /// o Sombreado e o Realista desenham e que o clique por fora pega. Vazio nos outros objetos.
    pub soltas: Vec<[u32; 2]>,
    /// Quanto (mm) os vértices **montados para a GPU** saem do lugar, na direção da normal de cada
    /// triângulo; 0 = nenhum. Só lê este campo quem monta vértices para a placa de vídeo e para o Realista
    /// (a BVH da luz indireta, pela cópia de [`crate::montagem::cena_do_desenho`]). A malha fica exata: a
    /// medida, a vista 2D do corte, a fita, a seleção por raio, a caixa e a exportação usam a malha. Hoje só a
    /// face "A demolir" usa (2 mm), para não piscar sobre a face nova (ver [`crate::reforma`]).
    pub afastamento_do_desenho_mm: f64,
    /// Dica para o desenho: as cópias rígidas de trechos desta malha (ver [`GrupoInterno`]). O desenho
    /// confere cada cópia antes de usar. Vazio em quem não é decoração de cópia única.
    pub grupos_internos: Vec<GrupoInterno>,
    /// As peças de uma decoração importada, em ordem, cobrindo a malha inteira; vazio nos outros objetos.
    /// Só o teto de triângulos usa: as cópias do mesmo modelo dividem a lista.
    pub pecas: Arc<[PecaDoObjeto]>,
}

/// Todos os objetos desenháveis. O id de cada um é a posição na lista mais 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CenaVista {
    pub objetos: Vec<ObjetoVista>,
    /// Tabela de aparências: o [`IdAparencia`] `n` (a partir de 1) é `aparencias[n - 1]`.
    pub aparencias: Vec<Aparencia>,
    /// Texturas (geradas ou fotos), indexadas por [`Aparencia::textura_cor`].
    pub texturas: Vec<TexturaCena>,
    /// Medidas reais de cada grupo ([`PapelIa::grupo`]) no sistema do próprio grupo, em mm:
    /// `[largura (X), profundidade (Y), altura (Z)]`. Um móvel girado no ambiente tem as medidas
    /// dele, não as da caixa do mundo. Grupo ausente: vale a caixa do mundo das peças dele.
    pub dimensoes_dos_grupos: BTreeMap<String, [f64; 3]>,
    /// Malhas-base de decorações no espaço local (mm), referenciadas por
    /// [`ObjetoVista::instancia`] para instanciamento na GPU. `CenaVista::montar` só registra a
    /// malha-base com 2 ou mais cópias; [`filtrada`](Self::filtrada) e o teto de triângulos copiam
    /// as bases e podem deixar 1 ou nenhuma cópia, por isso quem desenha confere a quantidade.
    pub malhas_base: Vec<MalhaMundo>,
}

impl CenaVista {
    /// Cena vazia.
    pub fn vazia() -> Self {
        Self::default()
    }

    /// Cópia da cena sem as decorações indicadas (mantendo os ids dos demais objetos).
    /// Usado pelo fusível do render e pela exportação sem alterar o projeto.
    pub fn sem_decoracoes(&self, excluidas: &BTreeSet<Id<ObjetoMalha>>) -> Self {
        if excluidas.is_empty() {
            return self.clone();
        }
        // Pela `filtrada`: os ids renumeram (1..n), como a cena que a GPU e a imagem esperam.
        self.filtrada(|o| match o.referencia {
            ReferenciaObjeto::Decoracao { malha } => !excluidas.contains(&malha),
            _ => true,
        })
    }

    /// Cópia da cena sem os objetos cujos `id`s estão em `excluidos` (os ids da cena **antes** desta
    /// chamada). Renumera os ids como [`filtrada`](Self::filtrada): quem encadear outra filtragem
    /// por `id` tem de usar os ids da cena original, antes de qualquer uma delas.
    pub fn sem_objetos_ids(&self, excluidos: &BTreeSet<u32>) -> Self {
        if excluidos.is_empty() {
            return self.clone();
        }
        self.filtrada(|o| !excluidos.contains(&o.id))
    }

    /// Procura um objeto pelo `id` numérico usado na BVH (`TrianguloBvh::objeto`).
    pub fn objeto_por_id(&self, id: u32) -> Option<&ObjetoVista> {
        self.objetos.iter().find(|o| o.id == id)
    }

    /// Acrescenta um objeto e devolve o id dado a ele.
    pub fn adicionar(
        &mut self,
        referencia: ReferenciaObjeto,
        nome: String,
        malha: MalhaMundo,
    ) -> u32 {
        let id = self.objetos.len() as u32 + 1;
        let caixa = malha.caixa();
        self.objetos.push(ObjetoVista {
            id,
            referencia,
            nome,
            malha,
            caixa,
            papel: None,
            dimensoes_mm: None,
            portadora: None,
            instancia: None,
            soltas: Vec::new(),
            afastamento_do_desenho_mm: 0.0,
            grupos_internos: Vec::new(),
            pecas: Arc::default(),
        });
        id
    }

    /// Acrescenta uma decoração que aparece **uma vez só** na cena: a malha local (mm) entra no
    /// objeto já posicionada por `transformacao` (local → mundo), sem clonar, e nada vai para
    /// [`malhas_base`](Self::malhas_base). Por isso o objeto fica sem [`ObjetoVista::instancia`].
    /// `grupos` são as cópias internas (ver [`GrupoInterno`]); só esta função os guarda.
    pub fn adicionar_decoracao_unica(
        &mut self,
        referencia: ReferenciaObjeto,
        nome: String,
        mut malha_local: MalhaMundo,
        transformacao: &Transformacao,
        grupos: Vec<GrupoInterno>,
    ) -> u32 {
        transformar_malha_no_lugar(&mut malha_local, transformacao);
        let id = self.adicionar(referencia, nome, malha_local);
        if let Some(o) = self.objetos.last_mut() {
            o.grupos_internos = grupos;
        }
        id
    }

    /// Registra uma malha-base no espaço local (mm) para compartilhamento entre instâncias de
    /// decoração na GPU e devolve o [`IdMalhaBase`] dela.
    pub fn registrar_malha_base(&mut self, malha: MalhaMundo) -> IdMalhaBase {
        let id = self.malhas_base.len() as IdMalhaBase;
        self.malhas_base.push(malha);
        id
    }

    /// Acrescenta uma decoração instanciada a partir de uma malha-base já registrada em
    /// [`malhas_base`](Self::malhas_base), posicionada por `transformacao` (local → mundo, mm).
    ///
    /// A malha em coordenadas do mundo continua preenchida em [`ObjetoVista::malha`] para os
    /// consumidores da CPU (seleção por raio, BVH da luz indireta, simplificação e teto de
    /// triângulos), enquanto o renderizador GPU usa a malha-base compartilhada + matriz de
    /// instância quando há duas ou mais cópias ativas da mesma base.
    pub fn adicionar_instancia_decoracao(
        &mut self,
        referencia: ReferenciaObjeto,
        nome: String,
        base: IdMalhaBase,
        transformacao: Transformacao,
    ) -> u32 {
        let malha = self
            .malhas_base
            .get(base as usize)
            .map(|m| transformar_malha(m, &transformacao))
            .unwrap_or_default();
        let id = self.objetos.len() as u32 + 1;
        let caixa = malha.caixa();
        self.objetos.push(ObjetoVista {
            id,
            referencia,
            nome,
            malha,
            caixa,
            papel: None,
            dimensoes_mm: None,
            portadora: None,
            instancia: Some(InstanciaDeMalha {
                base,
                transformacao,
            }),
            soltas: Vec::new(),
            afastamento_do_desenho_mm: 0.0,
            grupos_internos: Vec::new(),
            pecas: Arc::default(),
        });
        id
    }

    /// Acrescenta o desenho 3D das ferragens: cada desenho vira um objeto próprio
    /// ([`ReferenciaObjeto::FerragemDesenhada`]), com a aparência metálica das ferragens,
    /// levado ao mundo pela posição do móvel. Ele entra no grupo das chapas do móvel e como peça
    /// de móvel para os passes da IA (`TipoIa::Chapa`), e guarda a chapa portadora. Desenho de
    /// ferragem de móvel que não está no projeto, ou sem triângulos, é ignorado.
    pub fn acrescentar_ferragens_desenhadas(
        &mut self,
        projeto: &Projeto,
        desenhos: &[FerragemDesenhadaNaCena],
    ) {
        if desenhos.is_empty() {
            return;
        }
        let aparencia = self.aparencia_metal();
        let cor = [COR_METAL[0], COR_METAL[1], COR_METAL[2], 255];
        for d in desenhos {
            let Some(movel) = projeto.obter(d.movel) else {
                continue;
            };
            if d.triangulos.is_empty() {
                continue;
            }
            let t = projeto.posicao_do_movel_na_obra(movel);
            let sopa = d.triangulos.iter().map(|tri| {
                let v = tri.map(|p| t.aplicar(p));
                (v, cor, aparencia)
            });
            let malha = MalhaMundo::de_sopa_com_aparencia(sopa);
            let grupo = self
                .objetos
                .iter()
                .find_map(|o| match (o.referencia, &o.papel) {
                    (ReferenciaObjeto::Chapa { movel: m, .. }, Some(p)) if m == d.movel => {
                        Some(p.grupo.clone())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| movel.nome.clone());
            let nome = format!("Ferragem: {}", d.nome);
            let id = self.adicionar(
                ReferenciaObjeto::FerragemDesenhada {
                    movel: d.movel,
                    ferragem: d.ferragem,
                },
                nome,
                malha,
            );
            if let Some(o) = self.objetos.get_mut(id as usize - 1) {
                o.portadora = d.portadora;
            }
            self.definir_papel(
                id,
                PapelIa {
                    grupo,
                    tipo: TipoIa::Chapa,
                },
            );
        }
    }

    /// Define o papel (grupo e tipo) de um objeto nos passes da IA.
    pub fn definir_papel(&mut self, id: u32, papel: PapelIa) {
        if let Some(o) = id
            .checked_sub(1)
            .and_then(|i| self.objetos.get_mut(i as usize))
        {
            o.papel = Some(papel);
        }
    }

    /// Define as medidas reais da peça (ver [`ObjetoVista::dimensoes_mm`]).
    pub fn definir_dimensoes(&mut self, id: u32, dimensoes_mm: [f64; 3]) {
        if let Some(o) = id
            .checked_sub(1)
            .and_then(|i| self.objetos.get_mut(i as usize))
        {
            o.dimensoes_mm = Some(dimensoes_mm);
        }
    }

    /// Acrescenta uma aparência à tabela e devolve o índice dela (a partir de 1).
    pub fn adicionar_aparencia(&mut self, aparencia: Aparencia) -> IdAparencia {
        self.aparencias.push(aparencia);
        self.aparencias.len() as IdAparencia
    }

    /// O id da aparência "Metal" (dobradiça, maçaneta e pino) entre as da cena, se ela existe.
    /// Quem a acha pelo id (a vista do corte, a reforma) não depende da ordem da tabela.
    pub(crate) fn id_da_aparencia_metal(aparencias: &[Aparencia]) -> Option<IdAparencia> {
        let metal = Aparencia::opaca("Metal", COR_METAL, 0.35, 1.0);
        aparencias
            .iter()
            .position(|a| *a == metal)
            .map(|i| i as IdAparencia + 1)
    }

    /// A aparência metálica das ferragens: a que já está na cena, se há uma igual, ou uma nova.
    /// Assim o tubo do cabideiro e os desenhos compartilham a mesma.
    fn aparencia_metal(&mut self) -> IdAparencia {
        let metal = Aparencia::opaca("Metal", COR_METAL, 0.35, 1.0);
        match self.aparencias.iter().position(|a| *a == metal) {
            Some(indice) => indice as IdAparencia + 1,
            None => self.adicionar_aparencia(metal),
        }
    }

    /// A malha que a vista 2D do corte recebe de um objeto (M3 da revisão do PR 8). Numa esquadria, as
    /// dobradiças, as maçanetas e os pinos (aparência "Metal") não entram: são miúdos, e cada um custa
    /// triângulos e tempo na vista (a montagem do corte cresce com o quadrado das peças). O resto do objeto,
    /// e todo objeto que não é esquadria, sai como está. A malha 3D não muda.
    pub fn malha_do_corte(&self, objeto: &ObjetoVista) -> MalhaMundo {
        let m = &objeto.malha;
        if !matches!(objeto.referencia, ReferenciaObjeto::Abertura { .. }) {
            return m.clone();
        }
        let id_metal = Self::id_da_aparencia_metal(&self.aparencias);
        let sopa = m
            .triangulos
            .iter()
            .enumerate()
            .filter(|(i, _)| m.aparencias.get(*i).copied() != id_metal || id_metal.is_none())
            .map(|(i, t)| {
                let pontos = t.map(|k| m.posicoes[k as usize]);
                let cor = m.cores.get(i).copied().unwrap_or([255; 4]);
                let aparencia = m.aparencias.get(i).copied().unwrap_or(0);
                (pontos, cor, aparencia)
            });
        MalhaMundo::de_sopa_com_aparencia(sopa)
    }

    /// Acrescenta uma textura e devolve o índice dela (a partir de 0) para [`Aparencia::textura_cor`].
    pub fn adicionar_textura(&mut self, textura: TexturaCena) -> u32 {
        self.texturas.push(textura);
        (self.texturas.len() - 1) as u32
    }

    /// A aparência de um índice (0 e índices inexistentes dão `None`).
    pub fn aparencia(&self, id: IdAparencia) -> Option<&Aparencia> {
        id.checked_sub(1)
            .and_then(|i| self.aparencias.get(i as usize))
    }

    /// O objeto de um id (0 e ids inexistentes dão `None`).
    pub fn objeto(&self, id: u32) -> Option<&ObjetoVista> {
        id.checked_sub(1).and_then(|i| self.objetos.get(i as usize))
    }

    /// O id da cena de um objeto do projeto.
    pub fn id_de(&self, referencia: ReferenciaObjeto) -> Option<u32> {
        self.objetos
            .iter()
            .find(|o| o.referencia == referencia)
            .map(|o| o.id)
    }

    /// Caixa envolvente de tudo (vazia se não há objetos).
    pub fn caixa(&self) -> Caixa3 {
        self.objetos
            .iter()
            .fold(Caixa3::VAZIA, |c, o| c.uniao(o.caixa))
    }

    /// A cena **só do móvel** `movel`: as chapas dele, com os ids renumerados (o id é a posição
    /// na lista mais 1, como em toda cena). Serve à vista de edição do móvel (3D isolado); o que
    /// é de fabricação ou de arquivo **não** usa esta cena.
    ///
    /// - As decorações e as chapas dos outros móveis saem; a caixa de cada objeto fica como
    ///   estava, e [`caixa`](Self::caixa) é a da união dos que ficam.
    /// - As tabelas de aparências e de texturas seguem inteiras (as malhas citam índices delas).
    /// - As medidas dos grupos ([`dimensoes_dos_grupos`](Self::dimensoes_dos_grupos)) ficam só com
    ///   as dos grupos que sobraram.
    pub fn so_do_movel(&self, movel: Id<Movel>) -> Self {
        self.filtrada(|o| {
            matches!(
                o.referencia,
                ReferenciaObjeto::Chapa { movel: m, .. }
                    | ReferenciaObjeto::Ferragem { movel: m, .. }
                    | ReferenciaObjeto::FerragemDesenhada { movel: m, .. }
                    | ReferenciaObjeto::Bancada { movel: m }
                    if m == movel
            )
        })
    }

    /// Acrescenta as ferragens de móveis (ver [`FerragemNaCena`]) como caixas metálicas simples,
    /// levadas ao mundo pela posição do móvel. Cada uma é um objeto próprio
    /// ([`ReferenciaObjeto::Ferragem`]), no grupo das chapas do móvel e como peça de móvel para
    /// os passes da IA. Ferragem de móvel que não está no projeto é ignorada.
    pub fn acrescentar_ferragens(&mut self, projeto: &Projeto, ferragens: &[FerragemNaCena]) {
        if ferragens.is_empty() {
            return;
        }
        let aparencia = self.aparencia_metal();
        for f in ferragens {
            let Some(movel) = projeto.obter(f.movel) else {
                continue;
            };
            let (c, l, e) = (f.tamanho[0], f.tamanho[1], f.tamanho[2]);
            // Como as chapas: a caixa vai ao móvel (`f.local`) e o móvel ao mundo.
            let t = projeto.posicao_do_movel_na_obra(movel).compor(&f.local);
            let malha = MalhaMundo::caixa_orientada(
                &t,
                c,
                l,
                e,
                [COR_METAL[0], COR_METAL[1], COR_METAL[2], 255],
            )
            .com_aparencia(aparencia);
            // O grupo é o das chapas do móvel (o rótulo já é único na cena); sem chapa, o nome.
            let grupo = self
                .objetos
                .iter()
                .find_map(|o| match (o.referencia, &o.papel) {
                    (ReferenciaObjeto::Chapa { movel: m, .. }, Some(p)) if m == f.movel => {
                        Some(p.grupo.clone())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| movel.nome.clone());
            let id = self.adicionar(
                ReferenciaObjeto::Ferragem {
                    movel: f.movel,
                    no: f.no,
                },
                "Tubo do cabideiro".to_string(),
                malha,
            );
            self.definir_papel(
                id,
                PapelIa {
                    grupo,
                    tipo: TipoIa::Chapa,
                },
            );
            self.definir_dimensoes(id, [c, l, e]);
        }
    }

    /// A cena só com os objetos para os quais `manter` diz sim, com os ids **renumerados** (o
    /// id é a posição na lista mais 1, como em toda cena). É a base de [`so_do_movel`] e da
    /// prévia do gaveteiro (só as peças das gavetas).
    ///
    /// - A caixa de cada objeto fica como estava, e [`caixa`](Self::caixa) é a da união dos que
    ///   ficam.
    /// - As tabelas de aparências e de texturas seguem inteiras (as malhas citam índices delas).
    /// - As medidas dos grupos ([`dimensoes_dos_grupos`](Self::dimensoes_dos_grupos)) ficam só com
    ///   as dos grupos que sobraram.
    ///
    /// [`so_do_movel`]: Self::so_do_movel
    pub fn filtrada(&self, manter: impl Fn(&ObjetoVista) -> bool) -> Self {
        let mut objetos: Vec<ObjetoVista> =
            self.objetos.iter().filter(|o| manter(o)).cloned().collect();
        for (i, o) in objetos.iter_mut().enumerate() {
            o.id = i as u32 + 1;
        }
        let grupos: HashSet<&str> = objetos
            .iter()
            .filter_map(|o| o.papel.as_ref().map(|p| p.grupo.as_str()))
            .collect();
        let dimensoes_dos_grupos = self
            .dimensoes_dos_grupos
            .iter()
            .filter(|(g, _)| grupos.contains(g.as_str()))
            .map(|(g, d)| (g.clone(), *d))
            .collect();
        CenaVista {
            objetos,
            aparencias: self.aparencias.clone(),
            texturas: self.texturas.clone(),
            dimensoes_dos_grupos,
            malhas_base: self.malhas_base.clone(),
        }
    }

    /// A cena com todas as malhas levadas por `t` (uma transformação rígida: as caixas dos
    /// objetos são refeitas). Serve para ver o móvel no **sistema dele** (a frente em −Y), seja
    /// qual for o lugar e a rotação que ele tem na obra. As medidas dos grupos não mudam.
    pub fn transformada(&self, t: &Transformacao) -> Self {
        let mut nova = self.clone();
        for o in &mut nova.objetos {
            for p in &mut o.malha.posicoes {
                *p = t.aplicar(*p);
            }
            if let Some(inst) = &mut o.instancia {
                inst.transformacao = t.compor(&inst.transformacao);
            }
            // Os grupos internos são da posição antiga: sem eles, o desenho usa a malha inteira.
            o.grupos_internos.clear();
            o.caixa = o.malha.caixa();
        }
        nova
    }

    /// Move os objetos de id `ids` por `delta` (mm, no mundo da cena). Só a posição muda; a
    /// caixa do objeto é refeita. Ids que não existem são ignorados.
    pub fn deslocar_objetos(&mut self, ids: &[u32], delta: V3) {
        let translacao = Transformacao::translacao(delta[0], delta[1], delta[2]);
        for o in self.objetos.iter_mut().filter(|o| ids.contains(&o.id)) {
            for p in &mut o.malha.posicoes {
                *p = [p[0] + delta[0], p[1] + delta[1], p[2] + delta[2]];
            }
            if let Some(inst) = &mut o.instancia {
                inst.transformacao = translacao.compor(&inst.transformacao);
            }
            // Os grupos internos são da posição antiga: sem eles, o desenho usa a malha inteira.
            o.grupos_internos.clear();
            o.caixa = o.malha.caixa();
        }
    }

    /// Monta a cena de um projeto: uma caixa por chapa e uma malha por decoração cuja cena
    /// importada esteja em `importadas`. Sem as fotos do catálogo (ver
    /// [`montar_com_imagens`](Self::montar_com_imagens)).
    pub fn montar(projeto: &Projeto, importadas: &CenasImportadas) -> Self {
        Self::montar_com_imagens(projeto, importadas, &ImagensDoCatalogo::new())
    }

    /// Como [`montar`](Self::montar), com os bytes (PNG ou JPEG) das fotos do catálogo por recurso
    /// (`Material::textura`). Cada material vira uma [`Aparencia`] com textura:
    ///
    /// 1. a **foto** do catálogo, se o recurso está em `imagens` (cobre a chapa inteira:
    ///    `[comprimento, largura]`; fita: `[1000, largura da fita]`; outro: `[600, 600]` mm);
    /// 2. senão o **padrão gerado** de [`modelo::AparenciaMaterial::padrao`];
    /// 3. senão uma regra pelo **nome** do material ([`padrao_pelo_nome`]);
    /// 4. senão, só a cor do material (liso).
    ///
    /// As chapas levam UV em mm com o veio no `Chapa::veio` e as bordas com fita levam a aparência
    /// da fita.
    pub fn montar_com_imagens(
        projeto: &Projeto,
        importadas: &CenasImportadas,
        imagens: &ImagensDoCatalogo,
    ) -> Self {
        Self::montar_com_cache(
            projeto,
            importadas,
            imagens,
            &MalhasDoModeloLivre::new(),
            &mut ChavesDasTexturas::new(),
        )
    }

    /// Como [`montar_com_imagens`](Self::montar_com_imagens), guardando em `chaves` a chave de cada
    /// imagem do modelo importado: quem refaz a cena a cada edição (a sessão) passa o mesmo `chaves`
    /// e não recalcula o FNV dos bytes. Ver [`ChavesDasTexturas`].
    pub fn montar_com_cache(
        projeto: &Projeto,
        importadas: &CenasImportadas,
        imagens: &ImagensDoCatalogo,
        modelos_livres: &MalhasDoModeloLivre,
        chaves: &mut ChavesDasTexturas,
    ) -> Self {
        let mut cena = CenaVista::vazia();
        // Uma aparência por material do catálogo (e uma para "sem material").
        let mut por_material: HashMap<Option<Id<Material>>, IdAparencia> = HashMap::new();
        // A cor de cada material da montagem (a média da foto sai uma vez por material).
        let mut cores_por_material: HashMap<Id<Material>, [u8; 4]> = HashMap::new();
        let mut rotulos_dos_moveis: HashMap<Id<Movel>, String> = HashMap::new();
        let mut rotulos_usados: HashSet<String> = HashSet::new();
        let mut caixas_dos_moveis: HashMap<Id<Movel>, Caixa3> = HashMap::new();
        // Caixa de cada trecho do móvel (pela chave da chapa), para a bancada de móvel em L/U.
        let mut caixas_dos_trechos: HashMap<(Id<Movel>, u8), Caixa3> = HashMap::new();
        // Caixa das frentes de cada trecho: diz de que lado do trecho fica a frente (a bancada avança por ali).
        let mut frentes_dos_trechos: HashMap<(Id<Movel>, u8), Caixa3> = HashMap::new();
        let mut moveis_com_chapa_sem_trecho: HashSet<Id<Movel>> = HashSet::new();
        for (id_chapa, chapa) in projeto.chapas().iter() {
            let Some(movel) = projeto.obter(chapa.movel) else {
                continue;
            };
            let t = projeto
                .posicao_do_movel_na_obra(movel)
                .compor(&chapa.posicao);
            let cor = cor_da_montagem(
                &mut cores_por_material,
                projeto,
                chapa.material,
                imagens,
                chaves,
            );
            let mut aparencia_de = |cena: &mut CenaVista, id: Id<Material>| -> IdAparencia {
                *por_material
                    .entry(projeto.obter(id).map(|_| id))
                    .or_insert_with(|| {
                        // A cor vem do PRÓPRIO material (a fita preta num MDF branco é preta),
                        // nunca da chapa que pediu a aparência primeiro.
                        let a = aparencia_do_material(cena, projeto.obter(id), imagens, chaves);
                        cena.adicionar_aparencia(a)
                    })
            };
            let aparencia = aparencia_de(&mut cena, chapa.material);
            let (c, l, e) = (
                chapa.comprimento.mm(),
                chapa.largura.mm(),
                chapa.espessura.mm(),
            );
            // Sem recorte, a chapa inteira (uma caixa), sem passar pelas partes. Com recortes, as
            // partes retangulares (`partes_retangulares`) no mesmo objeto; a fita só nas faces que
            // estão sobre a borda. A comparação com a chapa inteira é em medidas inteiras (µm).
            let tem_recorte = chapa
                .usinagens
                .iter()
                .any(|u| matches!(u, Usinagem::Recorte { .. }));
            let partes_medidas = if tem_recorte {
                chapa.partes_retangulares()
            } else {
                Vec::new()
            };
            let inteira = [Medida::ZERO, chapa.comprimento, Medida::ZERO, chapa.largura];
            let com_recortes = !partes_medidas.is_empty() && partes_medidas != [inteira];
            let partes: Vec<[f64; 4]> = partes_medidas.iter().map(|p| p.map(|m| m.mm())).collect();
            let eixo_do_veio = EixoLocal::do_veio(chapa.veio);
            // Com chanfro (canto diagonal), as partes poligonais: a chapa sai com a forma real, e a
            // fita das faces laterais vem dos lados do contorno. Sem chanfro, o caminho de sempre.
            let poligonos = if tem_recorte {
                chapa.partes_poligonais()
            } else {
                Vec::new()
            };
            let com_chanfro =
                !poligonos.is_empty() && poligonos != retangulos_como_poligonos(&partes_medidas);
            let (malha, lados_do_chanfro) = if com_chanfro {
                let poligonos_um: Vec<Vec<[i64; 2]>> = poligonos
                    .iter()
                    .map(|p| {
                        p.iter()
                            .map(|q| [i64::from(q.x.um()), i64::from(q.y.um())])
                            .collect()
                    })
                    .collect();
                MalhaMundo::caixa_de_poligonos_veio(&t, c, l, e, &poligonos_um, cor, eixo_do_veio)
            } else if com_recortes {
                (
                    MalhaMundo::caixa_de_partes_veio(&t, c, l, e, &partes, cor, eixo_do_veio),
                    Vec::new(),
                )
            } else {
                (
                    MalhaMundo::caixa_orientada_veio(&t, c, l, e, cor, eixo_do_veio),
                    Vec::new(),
                )
            };
            let mut malha = malha.com_aparencia(aparencia);
            if com_chanfro {
                // Cada lado do contorno: a fita da borda da chapa, se está sobre uma borda; senão, a
                // fita do recorte (a aresta de recorte com fita que contém o lado).
                let arestas_do_recorte = chapa.arestas_de_recorte();
                for lado in &lados_do_chanfro {
                    let fita = match lado.borda {
                        Some(borda) => chapa.fitas.obter(borda),
                        None => arestas_do_recorte
                            .iter()
                            .filter(|(_, _, fita)| fita.is_some())
                            .find(|(p, q, _)| {
                                sobre_o_trecho_com_folga(
                                    lado.a,
                                    [i64::from(p.x.um()), i64::from(p.y.um())],
                                    [i64::from(q.x.um()), i64::from(q.y.um())],
                                ) && sobre_o_trecho_com_folga(
                                    lado.b,
                                    [i64::from(p.x.um()), i64::from(p.y.um())],
                                    [i64::from(q.x.um()), i64::from(q.y.um())],
                                )
                            })
                            .and_then(|(_, _, fita)| *fita),
                    };
                    let Some(fita) = fita.filter(|f| projeto.obter(*f).is_some()) else {
                        continue;
                    };
                    let da_fita = aparencia_de(&mut cena, fita);
                    for i in lado.triangulos {
                        malha.aparencias[i] = da_fita;
                    }
                }
            } else {
                for (borda, fita) in chapa.fitas.iter() {
                    let Some(fita) = fita.filter(|f| projeto.obter(*f).is_some()) else {
                        continue;
                    };
                    let da_fita = aparencia_de(&mut cena, fita);
                    let faces = if com_recortes {
                        MalhaMundo::triangulos_da_borda_nas_partes(&partes, c, l, borda)
                    } else {
                        MalhaMundo::triangulos_da_borda(borda).to_vec()
                    };
                    for i in faces {
                        malha.aparencias[i] = da_fita;
                    }
                }
            }
            let id_objeto = cena.adicionar(
                ReferenciaObjeto::Chapa {
                    chapa: id_chapa,
                    movel: chapa.movel,
                },
                chapa.nome_exibido().to_string(),
                malha,
            );
            // Para os passes da IA: a peça pertence ao grupo do móvel (rótulo único), com as
            // medidas reais dela e a caixa do móvel no sistema do próprio móvel (a chapa inteira,
            // também com recortes).
            let rotulo = rotulos_dos_moveis
                .entry(chapa.movel)
                .or_insert_with(|| rotulo_unico(&movel.nome, "Móvel", &mut rotulos_usados))
                .clone();
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo.clone(),
                    tipo: TipoIa::Chapa,
                },
            );
            cena.definir_dimensoes(id_objeto, [c, l, e]);
            let cantos: Vec<[f64; 3]> = (0..8)
                .map(|k| {
                    [
                        if k & 1 == 0 { 0.0 } else { c },
                        if k & 2 == 0 { 0.0 } else { l },
                        if k & 4 == 0 { 0.0 } else { e },
                    ]
                })
                .collect();
            let caixa_local = caixas_dos_moveis
                .entry(chapa.movel)
                .or_insert(Caixa3::VAZIA);
            for canto in &cantos {
                caixa_local.incluir(chapa.posicao.aplicar(*canto));
            }
            match chapa.chave() {
                Some(chave) => {
                    let caixa_trecho = caixas_dos_trechos
                        .entry((chapa.movel, chave.trecho))
                        .or_insert(Caixa3::VAZIA);
                    for canto in &cantos {
                        caixa_trecho.incluir(chapa.posicao.aplicar(*canto));
                    }
                    if matches!(
                        chapa.papel,
                        Papel::Porta | Papel::FrenteGaveta | Papel::FrenteFixa
                    ) {
                        let caixa_frentes = frentes_dos_trechos
                            .entry((chapa.movel, chave.trecho))
                            .or_insert(Caixa3::VAZIA);
                        for canto in &cantos {
                            caixa_frentes.incluir(chapa.posicao.aplicar(*canto));
                        }
                    }
                }
                None => {
                    moveis_com_chapa_sem_trecho.insert(chapa.movel);
                }
            }
        }
        for (movel, caixa) in &caixas_dos_moveis {
            if let Some(rotulo) = rotulos_dos_moveis.get(movel)
                && !caixa.e_vazia()
            {
                cena.dimensoes_dos_grupos.insert(
                    rotulo.clone(),
                    [
                        caixa.max[0] - caixa.min[0],
                        caixa.max[1] - caixa.min[1],
                        caixa.max[2] - caixa.min[2],
                    ],
                );
            }
        }
        // Bancadas visuais sobre os móveis (estritamente visuais, sem gerar chapa).
        for (id_movel, movel) in projeto.moveis().iter() {
            let Some(bancada) = &movel.bancada else {
                continue;
            };
            let Some(caixa_geral) = caixas_dos_moveis.get(&id_movel) else {
                continue;
            };
            // Móvel em L ou U (mais de um trecho, todos com chave): uma placa por trecho, para
            // não cobrir o vazio interno. Os demais continuam com a caixa envolvente.
            let mut trechos_do_movel: Vec<(u8, Caixa3, Option<Caixa3>)> = caixas_dos_trechos
                .iter()
                .filter(|((m, _), _)| *m == id_movel)
                .map(|((_, trecho), caixa)| {
                    (
                        *trecho,
                        *caixa,
                        frentes_dos_trechos.get(&(id_movel, *trecho)).copied(),
                    )
                })
                .collect();
            trechos_do_movel.sort_by_key(|(trecho, _, _)| *trecho);
            let caixas_locais: Vec<(Caixa3, Option<Caixa3>)> =
                if trechos_do_movel.len() > 1 && !moveis_com_chapa_sem_trecho.contains(&id_movel) {
                    trechos_do_movel
                        .into_iter()
                        .map(|(_, caixa, frentes)| (caixa, frentes))
                        .collect()
                } else {
                    vec![(*caixa_geral, None)]
                };
            // A bancada vai com a posição do móvel na obra (a cota do piso do ambiente entra aqui).
            let posicao_na_obra = projeto.posicao_do_movel_na_obra(movel);
            // Placas já postas neste móvel, em [x0, x1, y0, y1] no sistema do móvel: cada placa nova
            // é cortada onde encontra uma delas (uma termina na face da outra, sem sobrepor no canto).
            let mut postas: Vec<[f64; 4]> = Vec::new();
            for (caixa_local, frentes) in &caixas_locais {
                if caixa_local.e_vazia() {
                    continue;
                }
                let av = bancada.avanco_frontal_mm;
                let [x0, x1, y0, y1] = [
                    caixa_local.min[0],
                    caixa_local.max[0],
                    caixa_local.min[1],
                    caixa_local.max[1],
                ];
                // A placa avança pelo lado da frente do trecho (o avanço não vai para a ponta).
                let inteira = match lado_da_frente(caixa_local, frentes.as_ref()) {
                    LadoDaFrente::MenosY => [x0, x1, y0 - av, y1],
                    LadoDaFrente::MaisY => [x0, x1, y0, y1 + av],
                    LadoDaFrente::MenosX => [x0 - av, x1, y0, y1],
                    LadoDaFrente::MaisX => [x0, x1 + av, y0, y1],
                };
                let dz = bancada.espessura_mm;
                for [px0, px1, py0, py1] in subtrair_de_placas(inteira, &postas) {
                    let (dx, dy) = (px1 - px0, py1 - py0);
                    if !(dx > 1e-6 && dy > 1e-6 && dz > 1e-6) {
                        continue;
                    }
                    postas.push([px0, px1, py0, py1]);
                    let origem_local = Transformacao::translacao(px0, py0, caixa_local.max[2]);
                    let t = posicao_na_obra.compor(&origem_local);
                    let mat = projeto.obter(bancada.material);
                    let cor = cor_da_montagem(
                        &mut cores_por_material,
                        projeto,
                        bancada.material,
                        imagens,
                        chaves,
                    );
                    let aparencia = *por_material
                        .entry(mat.map(|_| bancada.material))
                        .or_insert_with(|| {
                            let a = aparencia_do_material(&mut cena, mat, imagens, chaves);
                            cena.adicionar_aparencia(a)
                        });
                    let malha = MalhaMundo::caixa_orientada_veio(&t, dx, dy, dz, cor, EixoLocal::X)
                        .com_aparencia(aparencia);
                    let id_objeto = cena.adicionar(
                        ReferenciaObjeto::Bancada { movel: id_movel },
                        format!("Bancada — {}", movel.nome),
                        malha,
                    );
                    let rotulo = rotulos_dos_moveis
                        .get(&id_movel)
                        .cloned()
                        .unwrap_or_else(|| rotulo_unico(&movel.nome, "Móvel", &mut rotulos_usados));
                    cena.definir_papel(
                        id_objeto,
                        PapelIa {
                            grupo: rotulo,
                            tipo: TipoIa::Chapa,
                        },
                    );
                    cena.definir_dimensoes(id_objeto, [dx, dy, dz]);
                }
            }
        }
        // Paredes do projeto (sempre presentes para seleção 3D; faces sem material usam aparência padrão).
        // Cada parede é a caixa menos os vãos das suas aberturas (porta, janela, vão), como na planta.
        let mut aberturas_por_parede: HashMap<Id<Parede>, Vec<(Id<Abertura>, &Abertura)>> =
            HashMap::new();
        for (id_ab, ab) in projeto.aberturas().iter() {
            aberturas_por_parede
                .entry(ab.parede)
                .or_default()
                .push((id_ab, ab));
        }
        // Materiais e aparências das esquadrias: uma aparência por material e uma por papel (não uma por
        // esquadria), para que 200 esquadrias não inchem a tabela.
        let mut ap_esquadria_branca: Option<IdAparencia> = None;
        let mut ap_vidro_esquadria: Option<IdAparencia> = None;
        let mut ap_metal_esquadria: Option<IdAparencia> = None;
        let mut aparencia_parede_padrao: Option<IdAparencia> = None;
        for (id_parede, parede) in projeto.paredes().iter() {
            let dx = parede.fim.x - parede.inicio.x;
            let dy = parede.fim.y - parede.inicio.y;
            let comprimento = dx.hypot(dy);
            if !(comprimento > 1e-6 && parede.espessura > 1e-6 && parede.altura > 1e-6) {
                continue;
            }
            let u = [dx / comprimento, dy / comprimento];
            let n = [-u[1], u[0]];
            let f0 = match parede.lado_referencia {
                LadoReferencia::Esquerdo => -parede.espessura,
                LadoReferencia::Centro => -parede.espessura / 2.0,
                LadoReferencia::Direito => 0.0,
            };
            // I3: o nível efetivo da parede (o próprio, ou o do ambiente). T5: sem nível, é o mais
            // baixo do projeto, como na fachada (S3).
            let z0 = projeto.vista().cota_da_parede(parede);
            let t = Transformacao {
                rotacao: [[u[0], n[0], 0.0], [u[1], n[1], 0.0], [0.0, 0.0, 1.0]],
                translacao: [parede.inicio.x + n[0] * f0, parede.inicio.y + n[1] * f0, z0],
            };
            let ap_base = *aparencia_parede_padrao.get_or_insert_with(|| {
                cena.adicionar_aparencia(Aparencia::opaca(
                    "Parede",
                    [
                        COR_PADRAO_PAREDE[0],
                        COR_PADRAO_PAREDE[1],
                        COR_PADRAO_PAREDE[2],
                    ],
                    RUGOSIDADE_PADRAO_PAREDE,
                    0.0,
                ))
            });
            let aberturas_desta = aberturas_por_parede
                .get(&id_parede)
                .map_or(&[][..], Vec::as_slice);
            let vaos = recortes_da_parede(
                comprimento,
                parede.altura,
                &aberturas_desta
                    .iter()
                    .map(|(_, ab)| *ab)
                    .collect::<Vec<_>>(),
            );
            let mut malha = MalhaMundo::caixa_com_vaos_veio(
                &t,
                comprimento,
                parede.espessura,
                parede.altura,
                &vaos,
                COR_PADRAO_PAREDE,
                EixoLocal::X,
            )
            .com_aparencia(ap_base);
            // Face direita (y = 0, normal -n) e esquerda (y = espessura, normal +n), pela normal.
            let espessura_no_mundo = [n[0], n[1], 0.0];
            if let Some(mat_id) = parede.material_face_direita {
                let mat = projeto.obter(mat_id);
                let ap = *por_material.entry(mat.map(|_| mat_id)).or_insert_with(|| {
                    let a = aparencia_do_material(&mut cena, mat, imagens, chaves);
                    cena.adicionar_aparencia(a)
                });
                let cor =
                    cor_da_montagem(&mut cores_por_material, projeto, mat_id, imagens, chaves);
                for i in triangulos_da_face_larga(&malha, espessura_no_mundo, -1.0) {
                    malha.aparencias[i] = ap;
                    malha.cores[i] = cor;
                }
            }
            if let Some(mat_id) = parede.material_face_esquerda {
                let mat = projeto.obter(mat_id);
                let ap = *por_material.entry(mat.map(|_| mat_id)).or_insert_with(|| {
                    let a = aparencia_do_material(&mut cena, mat, imagens, chaves);
                    cena.adicionar_aparencia(a)
                });
                let cor =
                    cor_da_montagem(&mut cores_por_material, projeto, mat_id, imagens, chaves);
                for i in triangulos_da_face_larga(&malha, espessura_no_mundo, 1.0) {
                    malha.aparencias[i] = ap;
                    malha.cores[i] = cor;
                }
            }
            let id_objeto = cena.adicionar(
                ReferenciaObjeto::Parede { parede: id_parede },
                "Parede".to_string(),
                malha,
            );
            let rotulo = rotulo_unico("Parede", "Parede", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Ambiente,
                },
            );
            cena.definir_dimensoes(id_objeto, [comprimento, parede.espessura, parede.altura]);
            // Esquadrias (PR 8): a porta ou a janela de cada abertura, no vão da parede, com a folha do tipo
            // dela. Vão sem folha não ganha esquadria. Abertura que não cabe inteira na parede sai recortada:
            // a parede e a esquadria ficam só com o pedaço que sobra dentro dela.
            for &(id_ab, ab) in aberturas_desta {
                let Some(malha) = malha_da_esquadria(
                    &mut cena,
                    projeto,
                    parede,
                    &t,
                    ab,
                    &mut por_material,
                    &mut cores_por_material,
                    imagens,
                    chaves,
                    [
                        &mut ap_esquadria_branca,
                        &mut ap_vidro_esquadria,
                        &mut ap_metal_esquadria,
                    ],
                ) else {
                    continue;
                };
                // Porta ou janela, com o nome do tipo (M5 da revisão do PR 8: a IA lê "Porta", não "Esquadria").
                let nome = match ab.tipo {
                    modelo::TipoAbertura::Porta => "Porta",
                    modelo::TipoAbertura::Janela => "Janela",
                    _ => "Vão",
                };
                let id_objeto = cena.adicionar(
                    ReferenciaObjeto::Abertura { abertura: id_ab },
                    nome.to_string(),
                    malha,
                );
                let rotulo = rotulo_unico(nome, nome, &mut rotulos_usados);
                cena.definir_papel(
                    id_objeto,
                    PapelIa {
                        grupo: rotulo,
                        tipo: TipoIa::Ambiente,
                    },
                );
                // Medidas próprias da esquadria (largura, espessura da parede, altura), como a parede tem.
                cena.definir_dimensoes(id_objeto, [ab.largura, parede.espessura, ab.altura]);
            }
        }
        // Aparências das decorações, por (recurso, material, textura da imagem): um triângulo com UV
        // e material com imagem que se lê usa a textura; os demais, só a cor. Cada imagem do modelo
        // vira **uma** textura da cena (por recurso e índice), por mais cópias que existam.
        type ChaveDaDecoracao = (Id<Recurso>, Option<usize>, Option<usize>);
        let mut por_cor: HashMap<ChaveDaDecoracao, IdAparencia> = HashMap::new();
        let mut texturas_do_modelo: HashMap<(Id<Recurso>, usize), u32> = HashMap::new();
        // Cópias de cada decoração por (recurso/unidade, partes omitidas). Só uma chave com duas ou
        // mais cópias vira malha-base compartilhada (instanciamento na GPU); a de uma cópia só entra
        // direto no objeto, sem guardar a base duas vezes.
        type ChaveBase = (ChaveCena, Vec<ParteDaMalha>);
        let mut decoracoes: Vec<(Id<ObjetoMalha>, &ObjetoMalha, ChaveBase)> = Vec::new();
        let mut copias_por_chave: HashMap<ChaveBase, usize> = HashMap::new();
        for (id_malha, objeto) in projeto.malhas_ativas() {
            let chave_cena = ChaveCena::do_objeto(objeto);
            let Some(importada) = importadas.get(&chave_cena) else {
                continue;
            };
            let partes = partes_ocultas_validas(importada, objeto);
            let em_quarentena = partes_em_quarentena_validas(importada, objeto);
            let mut omitidas = partes.validas;
            omitidas.extend(em_quarentena.isoladas);
            omitidas.sort_unstable();
            omitidas.dedup();
            let chave_base = (chave_cena, omitidas);
            *copias_por_chave.entry(chave_base.clone()).or_insert(0) += 1;
            decoracoes.push((id_malha, objeto, chave_base));
        }
        // Malha local de uma decoração, sem a posição da obra: a mesma para a malha-base e para a
        // cópia única. Cópia da montagem de material de `cena_vista_de_importada` (miniatura do
        // acervo): as duas têm de decidir igual. O teste `tests/decoracao_importada_igual_ao_projeto.rs`
        // compara. As aparências e as texturas entram na cena na ordem dos objetos, como antes.
        let mut malha_local_da_decoracao = |cena: &mut CenaVista,
                                            importada: &Arc<CenaImportada>,
                                            recurso: Id<Recurso>,
                                            omitidas: &[ParteDaMalha]|
         -> (MalhaMundo, Vec<TrechoDeNo>) {
            malha_da_decoracao(
                importada,
                &Transformacao::identidade(),
                omitidas,
                &mut |material, cor, com_uv| {
                    let textura = if com_uv {
                        material
                            .and_then(|i| importada.materiais.get(i))
                            .and_then(|m| m.textura_cor_base)
                            .filter(|&t| {
                                importada.texturas.get(t).is_some_and(|t| t.bytes.is_some())
                            })
                    } else {
                        None
                    };
                    let id = *por_cor
                        .entry((recurso, material, textura))
                        .or_insert_with(|| {
                            let mat_importado = material.and_then(|i| importada.materiais.get(i));
                            let nome = mat_importado
                                .and_then(|m| m.nome.as_deref())
                                .unwrap_or("Decoração");
                            let mut aparencia = if let Some(mat) = mat_importado.filter(|m| m.vidro)
                            {
                                // Decisão 6 (B08): material marcado `vidro` usa a aparência
                                // transparente do Axiordos (passe de vidro com Fresnel).
                                let transparencia = if mat.opacidade < 0.99 {
                                    (1.0 - mat.opacidade.clamp(0.0, 1.0) as f32).clamp(0.15, 0.95)
                                } else {
                                    0.85
                                };
                                let mut a =
                                    Aparencia::opaca(nome, [cor[0], cor[1], cor[2]], 0.05, 0.0);
                                a.cor_base[3] = cor[3];
                                a.transparencia = transparencia;
                                a
                            } else {
                                Aparencia::opaca(
                                    nome,
                                    [cor[0], cor[1], cor[2]],
                                    RUGOSIDADE_PADRAO_DECORACAO,
                                    0.0,
                                )
                            };
                            let imagem = textura.and_then(|t| {
                                let bytes = importada.texturas.get(t)?.bytes.as_ref()?;
                                Some((t, bytes))
                            });
                            if let Some((t, bytes)) = imagem {
                                // A imagem cobre 1 mm: os UV normalizados da malha valem como estão.
                                aparencia.textura_cor = Some(
                                    *texturas_do_modelo.entry((recurso, t)).or_insert_with(|| {
                                        let chave = chave_da_imagem(chaves, recurso, t, bytes);
                                        let imagem =
                                            ImagemDoCatalogo::com_chave(Arc::clone(bytes), chave);
                                        cena.adicionar_textura(TexturaCena::de_decoracao(imagem))
                                    }),
                                );
                            }
                            cena.adicionar_aparencia(aparencia)
                        });
                    (id, textura.is_some())
                },
            )
        };
        // A malha-base de cada chave e as peças dela (`None` = malha vazia, sem base).
        type BaseDaChave = Option<(IdMalhaBase, Arc<[PecaDoObjeto]>)>;
        let mut bases_por_chave: HashMap<ChaveBase, BaseDaChave> = HashMap::new();
        for (id_malha, objeto, chave_base) in decoracoes {
            let Some(importada) = importadas.get(&chave_base.0) else {
                continue;
            };
            let referencia = ReferenciaObjeto::Decoracao { malha: id_malha };
            let transformacao = projeto.posicao_da_malha_na_obra(objeto);
            let copias = copias_por_chave.get(&chave_base).copied().unwrap_or(0);
            let id_objeto = if copias < 2 {
                let (malha_local, trechos) =
                    malha_local_da_decoracao(&mut cena, importada, objeto.recurso, &chave_base.1);
                if malha_local.triangulos.is_empty() {
                    continue;
                }
                let grupos = grupos_internos(&trechos, &transformacao);
                let pecas = pecas_dos_trechos(importada, &trechos);
                let id = cena.adicionar_decoracao_unica(
                    referencia,
                    objeto.nome.clone(),
                    malha_local,
                    &transformacao,
                    grupos,
                );
                if let Some(o) = cena.objetos.last_mut() {
                    o.pecas = pecas;
                }
                id
            } else {
                let base = if let Some(existente) = bases_por_chave.get(&chave_base) {
                    existente.clone()
                } else {
                    let (malha_local, trechos) = malha_local_da_decoracao(
                        &mut cena,
                        importada,
                        objeto.recurso,
                        &chave_base.1,
                    );
                    let registrada = if malha_local.triangulos.is_empty() {
                        None
                    } else {
                        let pecas = pecas_dos_trechos(importada, &trechos);
                        Some((cena.registrar_malha_base(malha_local), pecas))
                    };
                    bases_por_chave.insert(chave_base, registrada.clone());
                    registrada
                };
                let Some((base, pecas)) = base else {
                    continue;
                };
                let id = cena.adicionar_instancia_decoracao(
                    referencia,
                    objeto.nome.clone(),
                    base,
                    transformacao,
                );
                if let Some(o) = cena.objetos.last_mut() {
                    o.pecas = pecas;
                }
                id
            };
            // Para os passes da IA: cada decoração é o seu próprio grupo, com rótulo único (o
            // mesmo conjunto dos móveis: uma decoração "Balcão" não cai no grupo do móvel
            // "Balcão"; duas cadeiras são dois grupos).
            let rotulo = rotulo_unico(&objeto.nome, "Decoração", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Decoracao,
                },
            );
        }
        // Modelos livres: a malha que o editor tesselou, levada à obra pela posição do objeto (com a cota do
        // piso do ambiente, como as demais peças). Modelagem do usuário: papel de chapa (trava forma e material).
        for (id_objeto, objeto) in projeto.modelos_livres().iter() {
            let Some(malha) = modelos_livres.get(&id_objeto) else {
                continue;
            };
            let mut mundo =
                transformar_malha(&malha.malha, &posicao_do_modelo_livre(projeto, objeto));
            // Aparência que vem de um material do projeto que ainda existe: a do catálogo, a mesma da chapa
            // (`por_material`). Material apagado ou sem referência: vale a aparência de reserva da malha.
            // A cor do material é calculada uma vez por aparência local (não por triângulo).
            let resolvidos: Vec<Option<(Id<Material>, [u8; 4])>> = (0..malha.aparencias.len())
                .map(|i| {
                    malha.do_projeto.get(i).copied().flatten().and_then(|id| {
                        projeto.obter(id).map(|_| {
                            let cor = cor_da_montagem(
                                &mut cores_por_material,
                                projeto,
                                id,
                                imagens,
                                chaves,
                            );
                            (id, cor)
                        })
                    })
                })
                .collect();
            let base: Vec<IdAparencia> = malha
                .aparencias
                .iter()
                .zip(&resolvidos)
                .map(|(a, r)| match r {
                    Some((id, _)) => *por_material.entry(Some(*id)).or_insert_with(|| {
                        let ap =
                            aparencia_do_material(&mut cena, projeto.obter(*id), imagens, chaves);
                        cena.adicionar_aparencia(ap)
                    }),
                    None => cena.adicionar_aparencia(a.clone()),
                })
                .collect();
            // A cor dos triângulos desse material é a do material agora (a cópia, nunca a malha guardada).
            for (i, ap) in mundo.aparencias.iter_mut().enumerate() {
                if *ap > 0 {
                    let local = *ap as usize - 1;
                    let do_material = resolvidos.get(local).copied().flatten();
                    if let (Some((_, cor)), Some(c)) = (do_material, mundo.cores.get_mut(i)) {
                        *c = cor;
                    }
                    *ap = base.get(local).copied().unwrap_or(0);
                }
            }
            let id_objeto_cena = cena.adicionar(
                ReferenciaObjeto::ModeloLivre { objeto: id_objeto },
                objeto.nome.clone(),
                mundo,
            );
            // As soltas vêm na mesma ordem de vértices da malha (`transformar_malha` só mexe nas posições).
            if let Some(o) = cena.objetos.last_mut() {
                o.soltas = malha.soltas.clone();
            }
            let rotulo = rotulo_unico(&objeto.nome, "Modelo livre", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto_cena,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Chapa,
                },
            );
        }
        let mut ap_estrutura =
            |cena: &mut CenaVista, mat: Option<Id<Material>>| -> ([u8; 4], IdAparencia) {
                let Some(id) = mat.filter(|id| projeto.obter(*id).is_some()) else {
                    return (COR_PADRAO_ESTRUTURA, 0);
                };
                let cor = cor_da_montagem(&mut cores_por_material, projeto, id, imagens, chaves);
                let ap = *por_material.entry(Some(id)).or_insert_with(|| {
                    let a = aparencia_do_material(cena, projeto.obter(id), imagens, chaves);
                    cena.adicionar_aparencia(a)
                });
                (cor, ap)
            };
        for (id_pilar, pilar) in projeto.pilares().iter() {
            let z0 = projeto.obter(pilar.nivel).map_or(0.0, |n| n.elevacao) + pilar.elevacao_base;
            let (cor, ap) = ap_estrutura(&mut cena, pilar.material);
            let malha = match pilar.perfil {
                PerfilPilar::Retangular {
                    centro,
                    largura,
                    profundidade,
                    angulo_graus,
                } => {
                    let t = Transformacao::translacao(centro.x, centro.y, z0)
                        .compor(&Transformacao::rotacao_z(angulo_graus))
                        .compor(&Transformacao::translacao(
                            -largura * 0.5,
                            -profundidade * 0.5,
                            0.0,
                        ));
                    MalhaMundo::caixa_orientada(&t, largura, profundidade, pilar.altura, cor)
                        .com_aparencia(ap)
                }
                PerfilPilar::Circular { centro, raio } => {
                    malha_cilindro([centro.x, centro.y, z0], raio, pilar.altura, 24, cor, ap)
                }
            };
            if malha.triangulos.is_empty() {
                continue;
            }
            let id_objeto = cena.adicionar(
                ReferenciaObjeto::Pilar { pilar: id_pilar },
                pilar.nome.clone(),
                malha,
            );
            let rotulo = rotulo_unico(&pilar.nome, "Pilar", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Ambiente,
                },
            );
        }
        for (id_viga, viga) in projeto.vigas().iter() {
            let dx = viga.fim.x - viga.inicio.x;
            let dy = viga.fim.y - viga.inicio.y;
            let comp = dx.hypot(dy);
            if comp <= 1e-6 {
                continue;
            }
            let z0 = projeto.obter(viga.nivel).map_or(0.0, |n| n.elevacao) + viga.elevacao_base;
            let (cor, ap) = ap_estrutura(&mut cena, viga.material);
            let t = Transformacao::translacao(viga.inicio.x, viga.inicio.y, z0)
                .compor(&Transformacao::rotacao_z(dy.atan2(dx).to_degrees()))
                .compor(&Transformacao::translacao(0.0, -viga.largura * 0.5, 0.0));
            let malha = MalhaMundo::caixa_orientada(&t, comp, viga.largura, viga.altura, cor)
                .com_aparencia(ap);
            let id_objeto = cena.adicionar(
                ReferenciaObjeto::Viga { viga: id_viga },
                viga.nome.clone(),
                malha,
            );
            let rotulo = rotulo_unico(&viga.nome, "Viga", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Ambiente,
                },
            );
        }
        for (id_laje, laje) in projeto.lajes().iter() {
            let z1 = projeto.obter(laje.nivel).map_or(0.0, |n| n.elevacao) + laje.elevacao_topo;
            let z0 = z1 - laje.espessura;
            let (cor, ap) = ap_estrutura(&mut cena, laje.material);
            let malha = malha_laje(&laje.contorno, &laje.aberturas, z0, z1, cor, ap);
            if malha.triangulos.is_empty() {
                continue;
            }
            let id_objeto = cena.adicionar(
                ReferenciaObjeto::Laje { laje: id_laje },
                laje.nome.clone(),
                malha,
            );
            let rotulo = rotulo_unico(&laje.nome, "Laje", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Ambiente,
                },
            );
        }
        crate::obra::acrescentar_objetos_de_obra(&mut cena, projeto);
        cena
    }
}

/// O rótulo de grupo de um móvel ou de uma decoração: o nome (ou `padrao` se vazio) e, se já está
/// em `usados`, "Nome (2)", "Nome (3)"... O rótulo escolhido entra em `usados`: os de móveis e
/// decorações vêm do mesmo conjunto, então nunca se repetem.
fn rotulo_unico(nome: &str, padrao: &str, usados: &mut HashSet<String>) -> String {
    let base = nome.trim();
    let base = if base.is_empty() { padrao } else { base };
    let mut r = base.to_string();
    let mut n = 1;
    while usados.contains(&r) {
        n += 1;
        r = format!("{base} ({n})");
    }
    usados.insert(r.clone());
    r
}

/// Fotos do catálogo: os bytes (PNG ou JPEG) de cada recurso de textura.
pub type ImagensDoCatalogo = BTreeMap<Id<Recurso>, Arc<[u8]>>;

/// A chave de conteúdo (FNV-1a) de cada imagem de modelo importado, por (recurso, índice da textura),
/// guardada entre montagens da cena. Calcular a chave é uma passada nos bytes (~1 ns por byte) e a
/// cena é refeita a cada edição, então a sessão guarda esta tabela. A entrada vale enquanto o `Arc`
/// dos bytes for o mesmo ([`Arc::ptr_eq`]): um reimporte que troca a imagem cria outro `Arc` e a
/// chave é refeita.
pub type ChavesDasTexturas = HashMap<(Id<Recurso>, usize), (Arc<[u8]>, u64)>;

/// A chave da imagem `t` do recurso, da tabela `chaves` se o `Arc` ainda for o mesmo; senão calcula
/// e guarda.
fn chave_da_imagem(
    chaves: &mut ChavesDasTexturas,
    recurso: Id<Recurso>,
    t: usize,
    bytes: &Arc<[u8]>,
) -> u64 {
    if let Some((guardado, chave)) = chaves.get(&(recurso, t))
        && Arc::ptr_eq(guardado, bytes)
    {
        return *chave;
    }
    let chave = fnv1a64(bytes);
    chaves.insert((recurso, t), (Arc::clone(bytes), chave));
    chave
}

/// Tamanho físico padrão, em mm, que a foto de um material cobre: a **chapa inteira**
/// (`[comprimento, largura]`, com o veio ao longo do comprimento); a fita, `[1000, largura]`;
/// outros materiais, `[600, 600]`.
pub fn tamanho_padrao_da_foto(tipo: &TipoMaterial) -> [f32; 2] {
    match tipo {
        TipoMaterial::Chapa {
            comprimento,
            largura,
            ..
        } => [comprimento.mm() as f32, largura.mm() as f32],
        TipoMaterial::Fita { largura, .. } => [1000.0, largura.mm() as f32],
        TipoMaterial::Outro => [600.0, 600.0],
    }
}

fn sem_acento(nome: &str) -> String {
    nome.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Regra pelo **nome** do material, para quem não cadastrou aparência nem foto: madeira (carvalho,
/// nogueira, freijó, ipê...), pedra (granito, quartzo, mármore), azulejo/porcelanato, concreto e
/// metal escovado (inox, aço, alumínio). A cor do material vira a cor média do padrão. Nome que
/// não casa (um "MDF Branco") fica liso. Devolve o padrão e se o material é um metal.
pub fn padrao_pelo_nome(nome: &str, cor: [u8; 3]) -> Option<(PadraoMaterial, bool)> {
    let n = sem_acento(nome);
    let tem = |chaves: &[&str]| chaves.iter().any(|k| n.contains(k));
    let clarear = |f: f32| cor.map(|c| (f32::from(c) * f).round().clamp(0.0, 255.0) as u8);
    let semente = crate::realista::texturas::fnv1a64(n.as_bytes()) as u32;
    if tem(&[
        "madeira",
        "carvalho",
        "nogueira",
        "freijo",
        "imbuia",
        "cedro",
        "pinus",
        "ipe",
        "jatoba",
        "louro",
        "tauari",
        "mogno",
        "cumaru",
        "amadeirad",
        "canela",
        "peroba",
    ]) {
        return Some((
            PadraoMaterial::Madeira {
                cor_clara: clarear(1.18),
                cor_escura: clarear(0.72),
                espacamento_mm: 6.0,
                semente,
            },
            false,
        ));
    }
    if tem(&["granito", "quartzo", "marmore", "silestone", "ardosia"]) {
        return Some((
            PadraoMaterial::Pedra {
                cor_base: cor,
                cor_clara: clarear(1.7),
                cor_escura: clarear(0.4),
                grao_mm: 3.0,
                semente,
            },
            false,
        ));
    }
    if tem(&["azulejo", "porcelanato", "ceramica", "revestimento"]) {
        return Some((
            PadraoMaterial::Azulejo {
                cor_peca: cor,
                cor_rejunte: clarear(0.8),
                peca_mm: [300.0, 600.0],
                rejunte_mm: 3.0,
                semente,
            },
            false,
        ));
    }
    if tem(&["concreto", "cimento"]) {
        return Some((PadraoMaterial::Concreto { cor, semente }, false));
    }
    // "aço" só como palavra inteira (não casa "braço" nem "espaço"), no meio ou no fim do nome.
    let palavra_aco = n
        .split(|c: char| !c.is_alphanumeric())
        .any(|palavra| palavra == "aco");
    if palavra_aco || tem(&["inox", "aluminio", "escovado"]) {
        return Some((PadraoMaterial::MetalEscovado { cor, semente }, true));
    }
    None
}

/// Os mapas de relevo e de rugosidade de uma foto do material, com os bytes do catálogo. Um mapa
/// sem bytes fica de fora (a foto segue com os outros). Com mapa de rugosidade, o valor do mapa é
/// a rugosidade da foto: a do material (`rugosidade`) não se aplica a ela.
fn mapas_da_foto(
    ap: Option<&modelo::AparenciaMaterial>,
    imagens: &ImagensDoCatalogo,
    chaves: &mut ChavesDasTexturas,
) -> MapasFoto {
    let Some(mapas) = ap.and_then(|x| x.mapas.as_ref()) else {
        return MapasFoto::default();
    };
    // A chave de cada mapa vem da tabela de chaves (não recalcula o FNV a cada montagem).
    let mut bytes = |r: Option<Id<Recurso>>| {
        let r = r?;
        let b = imagens.get(&r)?;
        let chave = chave_da_imagem(chaves, r, 0, b);
        Some(ImagemDoCatalogo::com_chave(Arc::clone(b), chave))
    };
    MapasFoto {
        relevo: bytes(mapas.relevo),
        rugosidade: bytes(mapas.rugosidade).map(|imagem| MapaDeRugosidade { imagem }),
    }
}

/// A malha da esquadria de uma abertura (PR 8), no mundo: a função pura `objetos::esquadria` no vão, com
/// o deslocamento do vão (posição e peitoril) e a transformação da parede. `None` se a abertura não é
/// porta ou janela, tem medida que a função recusa, ou não tem peça. Abertura que passa da parede sai
/// recortada no que sobra dentro dela, e a esquadria segue esse mesmo recorte.
///
/// As aparências vêm dos caches da cena: o material do detalhe (o mesmo da parede, por `por_material`);
/// sem material, branco para a folha e o vidro translúcido, como nos objetos; metal para as ferragens.
#[allow(clippy::too_many_arguments)]
fn malha_da_esquadria(
    cena: &mut CenaVista,
    projeto: &Projeto,
    parede: &Parede,
    t: &Transformacao,
    ab: &Abertura,
    por_material: &mut HashMap<Option<Id<Material>>, IdAparencia>,
    cores: &mut HashMap<Id<Material>, [u8; 4]>,
    imagens: &ImagensDoCatalogo,
    chaves: &mut ChavesDasTexturas,
    caches: [&mut Option<IdAparencia>; 3],
) -> Option<MalhaMundo> {
    if ab.tipo == modelo::TipoAbertura::Vao {
        return None;
    }
    // O mesmo retângulo que a parede recorta (M1 da revisão do PR 8): a esquadria ocupa o vão que a
    // parede tirou, sem tolerância própria, então não sobra buraco por fração de milímetro.
    let [x0, x1, z0, z1] =
        *recortes_da_parede(parede_comprimento(parede), parede.altura, &[ab]).first()?;
    let entrada = objetos::esquadria::EntradaDaEsquadria {
        tipo: ab.tipo,
        detalhe: ab.detalhe.as_ref(),
        largura: x1 - x0,
        altura: z1 - z0,
        espessura: parede.espessura,
        sentido: ab.sentido,
        referencia_positiva: parede.lado_referencia != LadoReferencia::Direito,
    };
    let esquadria = objetos::esquadria::esquadria(&entrada).ok()?;
    if esquadria.e_vazia() {
        return None;
    }
    let [caixilho_branco, vidro, metal] = caches;
    let material = ab.detalhe.as_ref().and_then(|d| d.material);
    let mut sopa = Vec::with_capacity(esquadria.triangulos());
    for peca in &esquadria.pecas {
        let (ap, cor) = match peca.papel {
            objetos::esquadria::Papel::Vidro => {
                let id = *vidro.get_or_insert_with(|| {
                    let mut a = Aparencia::opaca("Vidro", [204, 226, 235], 0.05, 0.0);
                    a.transparencia = 0.85;
                    cena.adicionar_aparencia(a)
                });
                (id, [204, 226, 235, 255])
            }
            objetos::esquadria::Papel::Metal => {
                let id = *metal.get_or_insert_with(|| cena.aparencia_metal());
                (id, [COR_METAL[0], COR_METAL[1], COR_METAL[2], 255])
            }
            objetos::esquadria::Papel::Marco | objetos::esquadria::Papel::Folha => {
                match material.and_then(|mat_id| projeto.obter(mat_id).map(|m| (mat_id, m))) {
                    Some((mat_id, mat)) => {
                        let id = *por_material.entry(Some(mat_id)).or_insert_with(|| {
                            let a = aparencia_do_material(cena, Some(mat), imagens, chaves);
                            cena.adicionar_aparencia(a)
                        });
                        (id, cor_da_montagem(cores, projeto, mat_id, imagens, chaves))
                    }
                    None => {
                        let id = *caixilho_branco.get_or_insert_with(|| {
                            cena.adicionar_aparencia(Aparencia::opaca(
                                "Esquadria",
                                [245, 245, 242],
                                0.6,
                                0.0,
                            ))
                        });
                        (id, [245, 245, 242, 255])
                    }
                }
            }
        };
        for tri in &peca.triangulos {
            let p = tri.map(|v| t.aplicar([v[0] + x0, v[1], v[2] + z0]));
            sopa.push((p, cor, ap));
        }
    }
    Some(MalhaMundo::de_sopa_com_aparencia(sopa))
}

/// O comprimento do eixo da parede (do início ao fim), em mm.
fn parede_comprimento(parede: &Parede) -> f64 {
    (parede.fim.x - parede.inicio.x).hypot(parede.fim.y - parede.inicio.y)
}

/// A aparência de um material do catálogo (`None` = sem material, que só tem a cor). Acrescenta a
/// textura à cena quando há uma. Ver [`CenaVista::montar_com_imagens`] para a precedência.
fn aparencia_do_material(
    cena: &mut CenaVista,
    material: Option<&Material>,
    imagens: &ImagensDoCatalogo,
    chaves: &mut ChavesDasTexturas,
) -> Aparencia {
    let nome = material.map_or("Chapa sem material", |m| m.nome.as_str());
    let cor = cor_na_cena(material, imagens, chaves);
    let mut a = Aparencia::opaca(nome, [cor[0], cor[1], cor[2]], RUGOSIDADE_PADRAO_CHAPA, 0.0);
    let Some(m) = material else {
        return a;
    };
    let ap = m.aparencia.as_ref();
    let foto = m.textura.and_then(|r| imagens.get(&r).map(|b| (r, b)));
    let tamanho = |padrao: [f32; 2]| {
        ap.and_then(|x| x.tamanho_mm)
            .map_or(padrao, |t| [t[0] as f32, t[1] as f32])
    };
    let mut metal_pela_regra = false;
    let textura = if let Some((r, bytes)) = foto {
        let chave = chave_da_imagem(chaves, r, 0, bytes);
        let imagem = ImagemDoCatalogo::com_chave(Arc::clone(bytes), chave);
        let mut t = TexturaCena::de_imagem(imagem, tamanho(tamanho_padrao_da_foto(&m.tipo)));
        t.mapas = mapas_da_foto(ap, imagens, chaves);
        Some(t)
    } else if let Some(p) = ap.and_then(|x| x.padrao.clone()) {
        let mut t = TexturaCena::gerada(p);
        t.tamanho_mm = tamanho(t.tamanho_mm);
        Some(t)
    } else if ap.is_none_or(|x| x.padrao.is_none()) {
        padrao_pelo_nome(&m.nome, [cor[0], cor[1], cor[2]]).map(|(p, metal)| {
            metal_pela_regra = metal;
            let mut t = TexturaCena::gerada(p);
            t.tamanho_mm = tamanho(t.tamanho_mm);
            t
        })
    } else {
        None
    };
    if let Some(t) = textura {
        a.textura_cor = Some(cena.adicionar_textura(t));
    }
    if metal_pela_regra {
        a.metalico = 1.0;
        a.rugosidade = 0.35;
    }
    if let Some(x) = ap {
        if let Some(v) = x.rugosidade {
            a.rugosidade = (v as f32).clamp(0.0, 1.0);
        }
        if let Some(v) = x.metalico {
            a.metalico = (v as f32).clamp(0.0, 1.0);
        }
        if let Some(v) = x.transparencia {
            a.transparencia = (v as f32).clamp(0.0, 1.0);
        }
        if let Some(v) = x.reflexo {
            a.reflexo = (v as f32).clamp(0.0, 1.0);
        }
    }
    a
}

/// Cor de um material: a dele, ou um tom de madeira tirado do nome; sem material, a cor padrão.
fn cor_do_material(material: Option<&Material>) -> [u8; 4] {
    match material {
        Some(m) => match m.cor {
            Some([r, g, b]) => [r, g, b, 255],
            None => cor_de_nome(&m.nome),
        },
        None => COR_PADRAO_CHAPA,
    }
}

/// A cor de um material na cena (Maquete e a cor de reserva da Realista). Ordem: a `cor` cadastrada;
/// senão, a média da foto do catálogo, em luz linear, se a foto está em `imagens` e pode ser lida;
/// senão, a cor tirada do nome ([`cor_do_material`]). Sem material, a cor padrão da chapa. A foto
/// cuja média não se lê cai no nome, como antes.
pub fn cor_na_cena(
    material: Option<&Material>,
    imagens: &ImagensDoCatalogo,
    chaves: &mut ChavesDasTexturas,
) -> [u8; 4] {
    let Some(m) = material else {
        return COR_PADRAO_CHAPA;
    };
    if m.cor.is_some() {
        return cor_do_material(Some(m));
    }
    if let Some((r, bytes)) = m.textura.and_then(|r| imagens.get(&r).map(|b| (r, b))) {
        let textura = textura_da_foto(chaves, m, r, bytes);
        if let Some([cr, cg, cb]) = cor_media::cor_srgb(&textura) {
            return [cr, cg, cb, 255];
        }
    }
    cor_do_material(Some(m))
}

/// Enche o cache de cores médias (`cor_media`) com as fotos dos materiais do projeto que não têm cor
/// cadastrada, para a montagem não ler os JPEGs um a um (cada foto de 2048 px leva cerca de 0,1 s,
/// quase tudo leitura). Uma conta por chave de conteúdo: dois materiais com os mesmos bytes contam
/// uma. Os fios são no máximo 4 e no máximo o número de fotos: uma foto de 8K ocupa cerca de 215 MiB
/// ao ser lida, e o limite de 4 é de memória. Com um fio só (o navegador não tem thread), roda ali.
/// Lista vazia não faz nada.
pub fn preparar_cores_das_fotos(
    projeto: &Projeto,
    imagens: &ImagensDoCatalogo,
    chaves: &mut ChavesDasTexturas,
) {
    let texturas = texturas_sem_cor(projeto, imagens, chaves);
    if texturas.is_empty() {
        return;
    }
    let fios = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(4)
        .min(texturas.len());
    let proximo = AtomicUsize::new(0);
    let trabalho = || {
        while let Some(textura) = texturas.get(proximo.fetch_add(1, Ordering::Relaxed)) {
            // Só enche o cache: a cor sai dele na montagem.
            let _ = cor_media::cor_srgb(textura);
        }
    };
    if fios <= 1 {
        trabalho();
    } else {
        std::thread::scope(|escopo| {
            for _ in 0..fios {
                escopo.spawn(trabalho);
            }
        });
    }
}

/// As texturas das fotos dos materiais sem cor cadastrada, na ordem da tabela de materiais, uma por
/// chave de conteúdo. Foto que falta em `imagens` fica de fora.
fn texturas_sem_cor(
    projeto: &Projeto,
    imagens: &ImagensDoCatalogo,
    chaves: &mut ChavesDasTexturas,
) -> Vec<TexturaCena> {
    let mut vistas = HashSet::new();
    let mut texturas = Vec::new();
    for (_, material) in projeto.materiais().iter() {
        if material.cor.is_some() {
            continue;
        }
        let Some((recurso, bytes)) = material
            .textura
            .and_then(|r| imagens.get(&r).map(|b| (r, b)))
        else {
            continue;
        };
        let textura = textura_da_foto(chaves, material, recurso, bytes);
        if vistas.insert(textura.fonte.chave()) {
            texturas.push(textura);
        }
    }
    texturas
}

/// A textura de cena da foto de um material, com a chave de conteúdo da tabela de chaves. É a mesma
/// usada pela cor (`cor_na_cena`) e pelo preparo (`preparar_cores_das_fotos`), para o cache de médias
/// reconhecer a foto.
fn textura_da_foto(
    chaves: &mut ChavesDasTexturas,
    material: &Material,
    recurso: Id<Recurso>,
    bytes: &Arc<[u8]>,
) -> TexturaCena {
    let chave = chave_da_imagem(chaves, recurso, 0, bytes);
    let imagem = ImagemDoCatalogo::com_chave(Arc::clone(bytes), chave);
    TexturaCena::de_imagem(imagem, tamanho_padrao_da_foto(&material.tipo))
}

/// A cor de um material dentro de uma montagem: calculada uma vez por material (o `HashMap` local
/// evita tocar o cache de médias por chapa).
fn cor_da_montagem(
    cores: &mut HashMap<Id<Material>, [u8; 4]>,
    projeto: &Projeto,
    id: Id<Material>,
    imagens: &ImagensDoCatalogo,
    chaves: &mut ChavesDasTexturas,
) -> [u8; 4] {
    *cores
        .entry(id)
        .or_insert_with(|| cor_na_cena(projeto.obter(id), imagens, chaves))
}

const COR_PADRAO_CHAPA: [u8; 4] = [214, 184, 140, 255];
const COR_PADRAO_ESTRUTURA: [u8; 4] = [192, 195, 200, 255];

fn malha_cilindro(
    base: V3,
    raio: f64,
    altura: f64,
    lados: usize,
    cor: [u8; 4],
    ap: IdAparencia,
) -> MalhaMundo {
    let [cx, cy, z0] = base;
    if !raio.is_finite() || raio <= 0.0 || !altura.is_finite() || altura <= 0.0 || lados < 3 {
        return MalhaMundo::default();
    }
    let z1 = z0 + altura;
    let mut sopa: Vec<([V3; 3], [u8; 4], IdAparencia)> = Vec::with_capacity(lados * 4);
    let ponto = |i: usize, z: f64| -> V3 {
        let ang = 2.0 * std::f64::consts::PI * (i as f64) / (lados as f64);
        let (sin, cos) = ang.sin_cos();
        [cx + raio * cos, cy + raio * sin, z]
    };
    let centro_inf = [cx, cy, z0];
    let centro_sup = [cx, cy, z1];
    for i in 0..lados {
        let j = (i + 1) % lados;
        let a0 = ponto(i, z0);
        let b0 = ponto(j, z0);
        let a1 = ponto(i, z1);
        let b1 = ponto(j, z1);
        // Tampo inferior (-Z)
        sopa.push(([centro_inf, b0, a0], cor, ap));
        // Tampo superior (+Z)
        sopa.push(([centro_sup, a1, b1], cor, ap));
        // Lateral (para fora)
        sopa.push(([a0, b0, b1], cor, ap));
        sopa.push(([a0, b1, a1], cor, ap));
    }
    MalhaMundo::de_sopa_com_aparencia(sopa)
}

fn area_assinada_2d(pts: &[PontoPlanta]) -> f64 {
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }
    let mut a = 0.0;
    for i in 0..n {
        let p = pts[i];
        let q = pts[(i + 1) % n];
        a += p.x * q.y - q.x * p.y;
    }
    a * 0.5
}

/// Triangula anéis fechados em 2D pela regra par-ímpar usando varredura por trapézios horizontais.
fn triangular_aneis_2d(aneis: &[&[PontoPlanta]]) -> Vec<[PontoPlanta; 3]> {
    struct Aresta {
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
    }
    let mut arestas = Vec::new();
    let mut ys = Vec::new();
    for anel in aneis {
        let n = anel.len();
        if n < 3 {
            continue;
        }
        for i in 0..n {
            let (a, b) = (anel[i], anel[(i + 1) % n]);
            if !(a.x.is_finite() && a.y.is_finite() && b.x.is_finite() && b.y.is_finite()) {
                return Vec::new();
            }
            if (a.y - b.y).abs() <= 1e-12 {
                continue;
            }
            let (a, b) = if a.y < b.y { (a, b) } else { (b, a) };
            arestas.push(Aresta {
                x0: a.x,
                y0: a.y,
                x1: b.x,
                y1: b.y,
            });
            ys.push(a.y);
            ys.push(b.y);
        }
    }
    if arestas.is_empty() {
        return Vec::new();
    }
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() <= 1e-12);
    arestas.sort_by(|p, q| p.y0.total_cmp(&q.y0));
    let mut saida = Vec::new();
    let mut ativas: Vec<usize> = Vec::new();
    let mut proxima = 0usize;
    let mut cruzamentos: Vec<(f64, f64, f64)> = Vec::new();
    for w in ys.windows(2) {
        let (y0, y1) = (w[0], w[1]);
        if y1 - y0 <= 1e-12 {
            continue;
        }
        while proxima < arestas.len() && arestas[proxima].y0 <= y0 + 1e-12 {
            ativas.push(proxima);
            proxima += 1;
        }
        ativas.retain(|&i| arestas[i].y1 >= y1 - 1e-12);
        if ativas.len() < 2 {
            continue;
        }
        let ym = (y0 + y1) * 0.5;
        cruzamentos.clear();
        for &i in &ativas {
            let a = &arestas[i];
            let dy = a.y1 - a.y0;
            let em = |y: f64| a.x0 + (a.x1 - a.x0) * (y - a.y0) / dy;
            cruzamentos.push((em(ym), em(y0), em(y1)));
        }
        cruzamentos.sort_by(|p, q| p.0.total_cmp(&q.0));
        for par in cruzamentos.chunks_exact(2) {
            let (e, d) = (par[0], par[1]);
            let a = PontoPlanta::novo(e.1, y0);
            let b = PontoPlanta::novo(d.1, y0);
            let c = PontoPlanta::novo(d.2, y1);
            let f = PontoPlanta::novo(e.2, y1);
            saida.push([a, b, c]);
            saida.push([a, c, f]);
        }
    }
    saida
}

pub(crate) fn malha_laje(
    contorno: &[PontoPlanta],
    aberturas: &[Vec<PontoPlanta>],
    z0: f64,
    z1: f64,
    cor: [u8; 4],
    ap: IdAparencia,
) -> MalhaMundo {
    if contorno.len() < 3 || z1 <= z0 {
        return MalhaMundo::default();
    }
    let mut aneis: Vec<&[PontoPlanta]> = Vec::with_capacity(1 + aberturas.len());
    aneis.push(contorno);
    for ab in aberturas {
        if ab.len() >= 3 {
            aneis.push(ab.as_slice());
        }
    }
    let tris_2d = triangular_aneis_2d(&aneis);
    if tris_2d.is_empty() {
        return MalhaMundo::default();
    }
    let mut sopa: Vec<([V3; 3], [u8; 4], IdAparencia)> = Vec::new();
    for [p0, p1, p2] in tris_2d {
        let cross = (p1.x - p0.x) * (p2.y - p0.y) - (p2.x - p0.x) * (p1.y - p0.y);
        if cross.abs() <= 1e-9 {
            continue;
        }
        let (q1, q2) = if cross > 0.0 { (p1, p2) } else { (p2, p1) };
        // Topo (+Z)
        sopa.push((
            [[p0.x, p0.y, z1], [q1.x, q1.y, z1], [q2.x, q2.y, z1]],
            cor,
            ap,
        ));
        // Base (-Z)
        sopa.push((
            [[p0.x, p0.y, z0], [q2.x, q2.y, z0], [q1.x, q1.y, z0]],
            cor,
            ap,
        ));
    }
    let mut adicionar_parede = |anel: &[PontoPlanta], anti_horario: bool| {
        let area = area_assinada_2d(anel);
        let inverter = if anti_horario { area < 0.0 } else { area > 0.0 };
        let n = anel.len();
        for i in 0..n {
            let (pa, pb) = if inverter {
                (anel[(i + 1) % n], anel[i])
            } else {
                (anel[i], anel[(i + 1) % n])
            };
            let a0 = [pa.x, pa.y, z0];
            let b0 = [pb.x, pb.y, z0];
            let a1 = [pa.x, pa.y, z1];
            let b1 = [pb.x, pb.y, z1];
            sopa.push(([a0, b0, b1], cor, ap));
            sopa.push(([a0, b1, a1], cor, ap));
        }
    };
    adicionar_parede(contorno, true);
    for ab in aberturas {
        if ab.len() >= 3 {
            adicionar_parede(ab, false);
        }
    }
    MalhaMundo::de_sopa_com_aparencia(sopa)
}

const COR_PADRAO_PAREDE: [u8; 4] = [236, 232, 224, 255];
const RUGOSIDADE_PADRAO_PAREDE: f32 = 0.90;

/// A cor das ferragens de metal (o tubo do cabideiro e os desenhos das dobradiças, corrediças e
/// puxadores): uma aparência só, a "Metal", criada na primeira vez.
const COR_METAL: [u8; 3] = [200, 200, 205];

/// Tom de madeira estável a partir de um nome (para materiais sem cor).
fn cor_de_nome(nome: &str) -> [u8; 4] {
    if nome.trim().is_empty() {
        return COR_PADRAO_CHAPA;
    }
    // FNV-1a de 32 bits: estável entre execuções e plataformas.
    let mut h: u32 = 0x811c_9dc5;
    for b in nome.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    let variacao = (h % 61) as i32 - 30;
    let c = |base: i32| (base + variacao).clamp(0, 255) as u8;
    [c(206), c(176), c(132), 255]
}

/// Matriz que leva um ponto do espaço do arquivo importado (em unidades do arquivo, com o
/// eixo "para cima" do arquivo) para milímetros com Z para cima, **sem** a posição do objeto.
fn matriz_de_unidade_e_eixo(importada: &CenaImportada) -> Mat4 {
    let s = importada.mm_por_unidade;
    use importador::cena::Eixo;
    // Colunas: imagens de X, Y, Z do arquivo.
    let (ex, ey, ez): (V3, V3, V3) = match importada.eixo_para_cima {
        Eixo::Z => ([s, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]),
        // Y para cima (glTF): (x, y, z) -> (x, -z, y).
        Eixo::Y => ([s, 0.0, 0.0], [0.0, 0.0, s], [0.0, -s, 0.0]),
        // X para cima: (x, y, z) -> (y, z, x).
        Eixo::X => ([0.0, 0.0, s], [s, 0.0, 0.0], [0.0, s, 0.0]),
    };
    [
        ex[0], ex[1], ex[2], 0.0, ey[0], ey[1], ey[2], 0.0, ez[0], ez[1], ez[2], 0.0, 0.0, 0.0,
        0.0, 1.0,
    ]
}

/// A rotação (3x3, por linhas, determinante +1) que leva as direções do espaço do arquivo,
/// em que o eixo "para cima" pode ser Y ou X, às do mundo (Z para cima). As medidas das
/// candidatas a chapa do importador ficam em mm **no espaço do arquivo**, depois da matriz
/// global do nó; esta rotação as leva ao mundo.
pub fn rotacao_do_eixo_para_cima(importada: &CenaImportada) -> [[f64; 3]; 3] {
    let m = matriz_de_unidade_e_eixo(importada);
    let s = importada.mm_por_unidade;
    // `m` é coluna-maior, com a unidade embutida: divide por ela para ficar só a rotação.
    let c = |linha: usize, coluna: usize| m[coluna * 4 + linha] / s;
    [
        [c(0, 0), c(0, 1), c(0, 2)],
        [c(1, 0), c(1, 1), c(1, 2)],
        [c(2, 0), c(2, 1), c(2, 2)],
    ]
}

/// A caixa P99 do laudo (mm, no espaço **do arquivo**, com o eixo "para cima" do arquivo; num glTF,
/// Y) levada ao espaço da vista (mm, Z para cima), que é o da malha da decoração sem a posição do
/// objeto. Os oito cantos giram pela mesma rotação de [`rotacao_do_eixo_para_cima`] e a caixa é a
/// envolvente deles. Com o eixo Z, a caixa não muda.
pub fn caixa_p99_no_espaco_da_vista(importada: &CenaImportada, caixa: [f64; 6]) -> [f64; 6] {
    let r = rotacao_do_eixo_para_cima(importada);
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for canto in 0..8usize {
        let p = [
            if canto & 1 == 0 { caixa[0] } else { caixa[3] },
            if canto & 2 == 0 { caixa[1] } else { caixa[4] },
            if canto & 4 == 0 { caixa[2] } else { caixa[5] },
        ];
        for (i, linha) in r.iter().enumerate() {
            let q = linha[0] * p[0] + linha[1] * p[1] + linha[2] * p[2];
            min[i] = min[i].min(q);
            max[i] = max[i].max(q);
        }
    }
    [min[0], min[1], min[2], max[0], max[1], max[2]]
}

/// A cena de **um** objeto importado, sozinho, pronta para o renderizador: a mesma montagem das decorações
/// do projeto (cor, material com vidro e textura de cor base), sem projeto. Usada pela miniatura do acervo
/// ([`crate::miniatura`]). Vazia se o modelo não tem triângulos.
pub fn cena_vista_de_importada(importada: &CenaImportada) -> CenaVista {
    // ATENÇÃO: a montagem de material abaixo é uma CÓPIA da de `montar_com_cache` (decorações do projeto).
    // As duas têm de decidir igual (cor, vidro, rugosidade, textura de cor). O teste
    // `tests/decoracao_importada_igual_ao_projeto.rs` compara as duas; mude as duas juntas.
    let mut cena = CenaVista::vazia();
    let recurso: Id<Recurso> = Id::novo();
    let mut chaves: ChavesDasTexturas = HashMap::new();
    let mut texturas_do_modelo: HashMap<usize, u32> = HashMap::new();
    let mut por_cor: HashMap<(Option<usize>, Option<usize>), IdAparencia> = HashMap::new();
    let (malha, _) = malha_da_decoracao(
        importada,
        &Transformacao::identidade(),
        &[],
        &mut |material, cor, com_uv| {
            let textura = if com_uv {
                material
                    .and_then(|i| importada.materiais.get(i))
                    .and_then(|m| m.textura_cor_base)
                    .filter(|&t| importada.texturas.get(t).is_some_and(|t| t.bytes.is_some()))
            } else {
                None
            };
            let id = *por_cor.entry((material, textura)).or_insert_with(|| {
                let mat_importado = material.and_then(|i| importada.materiais.get(i));
                let nome = mat_importado
                    .and_then(|m| m.nome.as_deref())
                    .unwrap_or("Decoração");
                let mut aparencia = if let Some(mat) = mat_importado.filter(|m| m.vidro) {
                    let transparencia = if mat.opacidade < 0.99 {
                        (1.0 - mat.opacidade.clamp(0.0, 1.0) as f32).clamp(0.15, 0.95)
                    } else {
                        0.85
                    };
                    let mut a = Aparencia::opaca(nome, [cor[0], cor[1], cor[2]], 0.05, 0.0);
                    a.cor_base[3] = cor[3];
                    a.transparencia = transparencia;
                    a
                } else {
                    Aparencia::opaca(
                        nome,
                        [cor[0], cor[1], cor[2]],
                        RUGOSIDADE_PADRAO_DECORACAO,
                        0.0,
                    )
                };
                if let Some(t) = textura
                    && let Some(bytes) = importada.texturas.get(t).and_then(|x| x.bytes.as_ref())
                {
                    let indice = *texturas_do_modelo.entry(t).or_insert_with(|| {
                        let chave = chave_da_imagem(&mut chaves, recurso, t, bytes);
                        let imagem = ImagemDoCatalogo::com_chave(Arc::clone(bytes), chave);
                        cena.adicionar_textura(TexturaCena::de_decoracao(imagem))
                    });
                    aparencia.textura_cor = Some(indice);
                }
                cena.adicionar_aparencia(aparencia)
            });
            (id, textura.is_some())
        },
    );
    if !malha.triangulos.is_empty() {
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "Objeto".to_string(),
            malha,
        );
    }
    cena
}

/// Caixa do modelo importado, em mm com Z para cima, **sem** a posição do objeto (como ele
/// ficaria com a transformação identidade). Serve para assentar a decoração no piso e ao
/// lado da obra. Vazia se o modelo não tem triângulos.
pub fn caixa_da_decoracao(importada: &CenaImportada) -> Caixa3 {
    malha_da_decoracao(
        importada,
        &Transformacao::identidade(),
        &[],
        &mut |_, _, _| (0, false),
    )
    .0
    .caixa()
}

/// Uma parte de um modelo importado (um nó com malha, ou um corpo solto dele) já em
/// coordenadas do mundo, para a prévia da tela de importação.
#[derive(Clone, Debug, PartialEq)]
pub struct ParteImportada {
    pub parte: ParteDaMalha,
    pub malha: MalhaMundo,
}

/// As partes de um modelo importado, uma por nó com malha e, nos nós com dois ou mais
/// corpos soltos, uma por corpo. Em coordenadas do mundo, com a posição do objeto
/// identidade. Partes sem triângulo desenhável ficam de fora.
pub fn partes_da_importada(importada: &CenaImportada) -> Vec<ParteImportada> {
    let eixo = matriz_de_unidade_e_eixo(importada);
    let mut partes = Vec::new();
    for (i, no) in importada.nos.iter().enumerate() {
        let Some(m) = no.malha.and_then(|m| importada.malhas.get(m)) else {
            continue;
        };
        let matriz = crate::matematica::multiplicar(&eixo, &no.matriz_global);
        let identidade = Transformacao::identidade();
        if no.corpos.len() >= 2 {
            for (c, corpo) in no.corpos.iter().enumerate() {
                let sopa = corpo
                    .triangulos
                    .iter()
                    .filter_map(|&t| m.triangulos.get(t))
                    .map(|t| triangulo_em_mundo(importada, t, &matriz, &identidade));
                let malha = MalhaMundo::de_sopa(sopa);
                if !malha.triangulos.is_empty() {
                    partes.push(ParteImportada {
                        parte: ParteDaMalha {
                            no: i,
                            corpo: Some(c),
                        },
                        malha,
                    });
                }
            }
        } else {
            let sopa = m
                .triangulos
                .iter()
                .map(|t| triangulo_em_mundo(importada, t, &matriz, &identidade));
            let malha = MalhaMundo::de_sopa(sopa);
            if !malha.triangulos.is_empty() {
                partes.push(ParteImportada {
                    parte: ParteDaMalha { no: i, corpo: None },
                    malha,
                });
            }
        }
    }
    partes
}

/// Um triângulo da malha importada levado ao mundo, com a cor do material.
fn triangulo_em_mundo(
    importada: &CenaImportada,
    tri: &importador::candidatas::Triangulo,
    matriz: &Mat4,
    posicao: &Transformacao,
) -> ([V3; 3], [u8; 4]) {
    let cor = tri
        .material
        .and_then(|i| importada.materiais.get(i))
        .map(|m| {
            let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            let alfa = if m.vidro {
                let opacidade = if m.opacidade < 0.99 {
                    m.opacidade.clamp(0.05, 0.95)
                } else {
                    0.15
                };
                (opacidade * 255.0).round() as u8
            } else {
                255
            };
            [c(m.cor_base[0]), c(m.cor_base[1]), c(m.cor_base[2]), alfa]
        })
        .unwrap_or(COR_PADRAO_MALHA);
    let mut v = [[0.0; 3]; 3];
    for (k, p) in tri.posicoes.iter().enumerate() {
        v[k] = posicao.aplicar(transformar_ponto(matriz, *p));
    }
    (v, cor)
}

/// As partes ocultas de uma decoração separadas pela impressão (ver [`ImpressaoDaParte`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartesOcultas {
    /// As que se escondem: sem impressão (projeto antigo) ou com a impressão igual à da
    /// leitura de hoje.
    pub validas: Vec<ParteDaMalha>,
    /// As que **não** se escondem: a impressão gravada na importação não bate com o que o
    /// importador produz hoje (o algoritmo ou os parâmetros mudaram, e o índice pode apontar
    /// para outra peça). Melhor mostrar a decoração duplicada sobre a chapa do que sumir com
    /// outra peça.
    pub que_nao_conferem: Vec<ParteDaMalha>,
}

/// Separa as `partes_ocultas` do objeto pelas impressões gravadas, contra a cena lida hoje.
///
/// Se uma parte também estiver em `partes_em_quarentena`, prevalece a quarentena e ela não entra
/// aqui.
pub fn partes_ocultas_validas(importada: &CenaImportada, objeto: &ObjetoMalha) -> PartesOcultas {
    let impressoes: HashMap<ParteDaMalha, &ImpressaoDaParte> = objeto
        .impressoes_das_partes
        .iter()
        .map(|i| (i.parte, i))
        .collect();
    let em_quarentena: HashSet<ParteDaMalha> =
        objeto.partes_em_quarentena.iter().copied().collect();
    let mut partes = PartesOcultas::default();
    for p in &objeto.partes_ocultas {
        if em_quarentena.contains(p) {
            continue;
        }
        match impressoes.get(p) {
            Some(i) if !impressao_confere(importada, i) => partes.que_nao_conferem.push(*p),
            _ => partes.validas.push(*p),
        }
    }
    partes
}

/// As partes em quarentena de uma decoração conferidas contra a cena lida hoje.
///
/// Ao contrário das partes ocultas, aqui o seguro quando a impressão não confere é **manter a
/// parte isolada** (`isoladas` inclui tanto as que conferem quanto as que não conferem) e avisar
/// a pessoa (`que_nao_conferem`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartesEmQuarentena {
    /// Todas as partes que continuam isoladas na cena.
    pub isoladas: Vec<ParteDaMalha>,
    /// As partes cuja impressão gravada não confere com a leitura de hoje (continuam em
    /// `isoladas`, mas geram aviso).
    pub que_nao_conferem: Vec<ParteDaMalha>,
}

/// Confere as `partes_em_quarentena` do objeto contra a cena lida hoje.
///
/// Partes cuja impressão não confere **continuam isoladas** e também entram em
/// `que_nao_conferem` para gerar aviso.
pub fn partes_em_quarentena_validas(
    importada: &CenaImportada,
    objeto: &ObjetoMalha,
) -> PartesEmQuarentena {
    let impressoes: HashMap<ParteDaMalha, &ImpressaoDaParte> = objeto
        .impressoes_das_partes_em_quarentena
        .iter()
        .map(|i| (i.parte, i))
        .collect();
    let mut partes = PartesEmQuarentena::default();
    for p in &objeto.partes_em_quarentena {
        partes.isoladas.push(*p);
        if let Some(i) = impressoes.get(p)
            && !impressao_confere(importada, i)
        {
            partes.que_nao_conferem.push(*p);
        }
    }
    partes
}

/// A impressão de uma parte na leitura de hoje (para gravar na importação): quantos triângulos
/// tem e a caixa dela no mundo, em décimos de milímetro. `None` se a parte não existe.
pub fn impressao_da_parte(
    importada: &CenaImportada,
    parte: ParteDaMalha,
) -> Option<ImpressaoDaParte> {
    let no = importada.nos.get(parte.no)?;
    let malha = no.malha.and_then(|m| importada.malhas.get(m))?;
    let matriz =
        crate::matematica::multiplicar(&matriz_de_unidade_e_eixo(importada), &no.matriz_global);
    let mut caixa = Caixa3::VAZIA;
    let mut incluir = |t: &importador::candidatas::Triangulo| {
        for p in t.posicoes {
            caixa.incluir(transformar_ponto(&matriz, p));
        }
    };
    let triangulos = match parte.corpo {
        Some(c) => {
            let corpo = no.corpos.get(c)?;
            corpo
                .triangulos
                .iter()
                .filter_map(|&t| malha.triangulos.get(t))
                .for_each(&mut incluir);
            corpo.triangulos.len()
        }
        None => {
            malha.triangulos.iter().for_each(&mut incluir);
            malha.triangulos.len()
        }
    };
    let decimos = |v: f64| (v * 10.0).round() as i64;
    let (min, max) = (caixa.min, caixa.max);
    let caixa = (triangulos > 0 && min.iter().chain(&max).all(|v| v.is_finite())).then(|| {
        [
            decimos(min[0]),
            decimos(min[1]),
            decimos(min[2]),
            decimos(max[0]),
            decimos(max[1]),
            decimos(max[2]),
        ]
    });
    Some(ImpressaoDaParte {
        parte,
        triangulos: u32::try_from(triangulos).unwrap_or(u32::MAX),
        caixa,
    })
}

/// A impressão gravada bate com a da leitura de hoje: o mesmo número de triângulos e a caixa
/// no mesmo lugar (com folga de um décimo de milímetro, para o arredondamento).
pub fn impressao_confere(importada: &CenaImportada, gravada: &ImpressaoDaParte) -> bool {
    let Some(atual) = impressao_da_parte(importada, gravada.parte) else {
        return false;
    };
    if atual.triangulos != gravada.triangulos {
        return false;
    }
    match (gravada.caixa, atual.caixa) {
        (Some(a), Some(b)) => a.iter().zip(&b).all(|(x, y)| (x - y).abs() <= 1),
        (None, None) | (None, Some(_)) => true,
        (Some(_), None) => false,
    }
}

/// As partes ocultas indexadas: um nó oculto inteiro, e os corpos ocultos de cada nó. Montadas
/// uma vez por malha, para o custo ser nós + ocultas (e não nós × ocultas).
struct Ocultas {
    nos: HashSet<usize>,
    corpos: HashMap<usize, HashSet<usize>>,
}

impl Ocultas {
    fn de(partes: &[ParteDaMalha]) -> Self {
        let mut nos = HashSet::new();
        let mut corpos: HashMap<usize, HashSet<usize>> = HashMap::new();
        for p in partes {
            match p.corpo {
                None => {
                    nos.insert(p.no);
                }
                Some(c) => {
                    corpos.entry(p.no).or_default().insert(c);
                }
            }
        }
        Ocultas { nos, corpos }
    }
}

/// A malha da decoração em coordenadas do mundo, sem as `ocultas`: um nó oculto (`corpo:
/// None`) some inteiro; um corpo oculto tira só os triângulos dele. `aparencia_de(material, cor,
/// com_uv)` dá a [`IdAparencia`] de um triângulo e se ela é texturizada: recebe o material do arquivo
/// importado (`None` = sem material), a cor dele e se o triângulo tem coordenadas de textura. Só os
/// triângulos texturizados levam `uvs` (normalizadas: 1 = uma imagem; com a origem em cima, como a
/// cena guarda). Devolve também um [`TrechoDeNo`] por nó que gerou triângulo, para [`grupos_internos`].
fn malha_da_decoracao(
    importada: &CenaImportada,
    posicao: &Transformacao,
    ocultas: &[ParteDaMalha],
    aparencia_de: &mut dyn FnMut(Option<usize>, [u8; 4], bool) -> (IdAparencia, bool),
) -> (MalhaMundo, Vec<TrechoDeNo>) {
    let eixo = matriz_de_unidade_e_eixo(importada);
    let ocultas = Ocultas::de(ocultas);
    // Cada triângulo vai direto ao montador, sem uma lista intermediária: a soldagem e as UV (só as
    // dos texturizados, ver `MontadorDeMalha`) saem iguais às de juntar a sopa antes.
    let mut montador = MontadorDeMalha::default();
    let mut trechos: Vec<TrechoDeNo> = Vec::new();
    for (i, no) in importada.nos.iter().enumerate() {
        let Some(indice_malha) = no.malha else {
            continue;
        };
        let Some(malha) = importada.malhas.get(indice_malha) else {
            continue;
        };
        if ocultas.nos.contains(&i) {
            continue;
        }
        let triangulos_ocultos: HashSet<usize> = ocultas
            .corpos
            .get(&i)
            .into_iter()
            .flatten()
            .filter_map(|&c| no.corpos.get(c))
            .flat_map(|c| c.triangulos.iter().copied())
            .collect();
        let mut corpos_ocultos: Vec<usize> = ocultas
            .corpos
            .get(&i)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&c| c < no.corpos.len())
            .collect();
        corpos_ocultos.sort_unstable();
        let m = crate::matematica::multiplicar(&eixo, &no.matriz_global);
        let antes = montador.triangulos();
        for (t, tri) in malha.triangulos.iter().enumerate() {
            if triangulos_ocultos.contains(&t) {
                continue;
            }
            let (v, cor) = triangulo_em_mundo(importada, tri, &m, posicao);
            let (aparencia, texturizado) = aparencia_de(tri.material, cor, tri.uvs.is_some());
            let uv = tri
                .uvs
                .filter(|_| texturizado)
                .map(|uvs| uvs.map(|[u, v]| [u as f32, v as f32]));
            montador.empurrar(v, cor, aparencia, uv);
        }
        let depois = montador.triangulos();
        if depois > antes {
            trechos.push(TrechoDeNo {
                triangulos: antes..depois,
                no: i,
                malha: indice_malha,
                corpos_ocultos,
                matriz: m,
            });
        }
    }
    (montador.terminar(), trechos)
}

/// Um nó de uma decoração importada que gerou triângulos: os triângulos dele na malha montada, a malha
/// do arquivo, os corpos ocultos (ordenados) e a matriz do nó (eixo e matriz global, em mm, coluna-maior).
#[derive(Clone, Debug)]
struct TrechoDeNo {
    triangulos: Range<u32>,
    /// Índice do nó em `importada.nos` (para o nome da peça, ver [`pecas_dos_trechos`]).
    no: usize,
    malha: usize,
    corpos_ocultos: Vec<usize>,
    matriz: Mat4,
}

/// Nome de um nó para a peça: o dele, sem espaços nas pontas, ou o do primeiro pai com nome (sobe
/// no máximo `nos.len()` passos, para um arquivo com ciclo de pais não travar). Vazio se nenhum tem
/// nome; índice inválido também devolve vazio.
fn nome_da_peca(importada: &CenaImportada, no: usize) -> String {
    let mut atual = Some(no);
    for _ in 0..importada.nos.len() {
        let Some(i) = atual else { break };
        let Some(n) = importada.nos.get(i) else {
            break;
        };
        if let Some(nome) = n.nome.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            return nome.to_string();
        }
        atual = n.pai;
    }
    String::new()
}

/// As peças de uma decoração: um [`PecaDoObjeto`] por trecho, na ordem dos trechos (a da malha montada).
fn pecas_dos_trechos(importada: &CenaImportada, trechos: &[TrechoDeNo]) -> Arc<[PecaDoObjeto]> {
    trechos
        .iter()
        .map(|t| PecaDoObjeto {
            nome: nome_da_peca(importada, t.no),
            triangulos: t.triangulos.clone(),
        })
        .collect()
}

/// Bases tentadas em cada balde de [`grupos_internos`]. O que sobra no balde fica direto, sem grupo.
/// O limite só protege contra arredondamento na chave e contra matrizes estranhas que caem no mesmo
/// balde sem serem cópias; não é um limite de desempenho para cenas comuns.
const BASES_POR_BALDE: usize = 8;

/// Chave de balde de um trecho: trechos com chaves diferentes quase nunca são cópias rígidas um do outro;
/// na divisa do arredondamento só se perde economia.
/// A forma é G = MᵀM dividida pelo traço de G (M é a parte linear da matriz), arredondada em 1e-4; a
/// escala é o ln do traço, também em 1e-4. Errar no arredondamento só perde economia: a prova final
/// é [`transformacao_rigida`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ChaveDeBalde {
    malha: usize,
    corpos_ocultos: Vec<usize>,
    triangulos: usize,
    sinal_do_determinante: i8,
    escala: i64,
    forma: [i64; 6],
}

/// A chave de balde do trecho, ou `None` se ele fica fora dos baldes (número não finito, traço não
/// positivo ou determinante zero). Se uma cópia é a base girada (M2 = R·M1), então M2ᵀM2 = M1ᵀM1,
/// porque RᵀR = I: a forma não muda com a rotação.
fn chave_de_balde(trecho: &TrechoDeNo) -> Option<ChaveDeBalde> {
    let m = &trecho.matriz;
    if !m.iter().all(|v| v.is_finite()) {
        return None;
    }
    // Colunas da parte linear (coluna-maior: `m[coluna * 4 + linha]`).
    let colunas: [V3; 3] = [0, 1, 2].map(|c| [m[c * 4], m[c * 4 + 1], m[c * 4 + 2]]);
    let determinante = dot(colunas[0], cruz(colunas[1], colunas[2]));
    let traco: f64 = colunas.iter().map(|c| dot(*c, *c)).sum();
    if determinante == 0.0 || !traco.is_finite() || traco <= 0.0 {
        return None;
    }
    let mut forma = [0i64; 6];
    for (k, (a, b)) in [(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)]
        .into_iter()
        .enumerate()
    {
        forma[k] = (dot(colunas[a], colunas[b]) / traco * 1e4).round() as i64;
    }
    Some(ChaveDeBalde {
        malha: trecho.malha,
        corpos_ocultos: trecho.corpos_ocultos.clone(),
        triangulos: trecho.triangulos.len(),
        sinal_do_determinante: if determinante > 0.0 { 1 } else { -1 },
        escala: (traco.ln() * 1e4).round() as i64,
        forma,
    })
}

/// Junta os trechos que são cópias rígidas da base (o primeiro, com a mesma malha, os mesmos corpos
/// ocultos e o mesmo número de triângulos). Uma cópia só entra se a matriz dela, relativa à base, é
/// rígida (ver [`transformacao_rigida`]). A transformação sai no mundo: `posicao` ∘ relativa ∘ inversa
/// de `posicao`. Os trechos são separados em baldes por [`chave_de_balde`], para não comparar todos com
/// todos. Os grupos saem ordenados por `base.start`.
fn grupos_internos(trechos: &[TrechoDeNo], posicao: &Transformacao) -> Vec<GrupoInterno> {
    grupos_internos_e_pares(trechos, posicao).0
}

/// O laço de [`grupos_internos`], com o número de pares comparados (o custo, para o teste). Em cada
/// balde são tentadas no máximo [`BASES_POR_BALDE`] bases.
fn grupos_internos_e_pares(
    trechos: &[TrechoDeNo],
    posicao: &Transformacao,
) -> (Vec<GrupoInterno>, usize) {
    let inversa_posicao = posicao.inversa();
    let mut baldes: HashMap<ChaveDeBalde, Vec<usize>> = HashMap::new();
    for (i, trecho) in trechos.iter().enumerate() {
        if let Some(chave) = chave_de_balde(trecho) {
            baldes.entry(chave).or_default().push(i);
        }
    }
    let mut usados = vec![false; trechos.len()];
    let mut grupos = Vec::new();
    let mut pares = 0;
    for indices in baldes.values() {
        let mut bases_tentadas = 0;
        for (k, &i) in indices.iter().enumerate() {
            if usados[i] {
                continue;
            }
            if bases_tentadas == BASES_POR_BALDE {
                break;
            }
            let base = &trechos[i];
            let Some(inversa_base) = crate::matematica::inversa(&base.matriz) else {
                continue;
            };
            bases_tentadas += 1;
            let mut copias = Vec::new();
            for &j in &indices[k + 1..] {
                pares += 1;
                let outro = &trechos[j];
                if usados[j]
                    || outro.malha != base.malha
                    || outro.corpos_ocultos != base.corpos_ocultos
                    || outro.triangulos.len() != base.triangulos.len()
                {
                    continue;
                }
                let relativa = crate::matematica::multiplicar(&outro.matriz, &inversa_base);
                let Some(rigida) = transformacao_rigida(&relativa) else {
                    continue;
                };
                usados[j] = true;
                copias.push((
                    outro.triangulos.clone(),
                    posicao.compor(&rigida).compor(&inversa_posicao),
                ));
            }
            if !copias.is_empty() {
                usados[i] = true;
                grupos.push(GrupoInterno {
                    base: base.triangulos.clone(),
                    copias,
                });
            }
        }
    }
    grupos.sort_by_key(|g| g.base.start);
    (grupos, pares)
}

/// A transformação rígida de uma matriz afim coluna-maior (`m[coluna * 4 + linha]`): a parte linear
/// tem linhas de norma 1, ortogonais entre si (folga de 1e-6), e determinante positivo. `None` se não é
/// rígida (espelho, escala, cisalhamento) ou se algum número não é finito.
fn transformacao_rigida(m: &Mat4) -> Option<Transformacao> {
    if !m.iter().all(|v| v.is_finite()) {
        return None;
    }
    const FOLGA: f64 = 1e-6;
    let linhas: [V3; 3] = [0, 1, 2].map(|i| [m[i], m[4 + i], m[8 + i]]);
    for i in 0..3 {
        for j in 0..3 {
            let esperado = if i == j { 1.0 } else { 0.0 };
            if (dot(linhas[i], linhas[j]) - esperado).abs() > FOLGA {
                return None;
            }
        }
    }
    if dot(linhas[0], cruz(linhas[1], linhas[2])) <= 0.0 {
        return None;
    }
    Some(Transformacao {
        translacao: [m[12], m[13], m[14]],
        rotacao: linhas,
    })
}

/// Posição de um modelo livre na obra, em mm: a do objeto com a cota do piso do ambiente dele.
pub fn posicao_do_modelo_livre(projeto: &Projeto, objeto: &ObjetoLivre) -> Transformacao {
    projeto.posicao_do_modelo_livre_na_obra(objeto)
}

/// Copia uma malha-base aplicando a transformação rígida `t` às posições (triângulos, cores,
/// aparências, UV e arestas permanecem iguais).
fn transformar_malha(base: &MalhaMundo, t: &Transformacao) -> MalhaMundo {
    let mut malha = base.clone();
    transformar_malha_no_lugar(&mut malha, t);
    malha
}

/// Aplica a transformação rígida `t` às posições da malha, no próprio lugar (sem copiar a malha).
/// É a conta única de [`transformar_malha`] e de [`CenaVista::adicionar_decoracao_unica`].
fn transformar_malha_no_lugar(malha: &mut MalhaMundo, t: &Transformacao) {
    for p in &mut malha.posicoes {
        *p = t.aplicar(*p);
    }
}

const COR_PADRAO_MALHA: [u8; 4] = [190, 192, 200, 255];

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ponta_arredondada_na_juncao_conta_como_sobre_a_aresta_do_chanfro() {
        // Hipotenusa de (0, 0) a (322000, 322000) µm; a junção arredondada cai 1 µm fora da reta.
        let (a, b) = ([0, 0], [322_000, 322_000]);
        let v = [150_000, 150_001];
        assert!(!sobre_o_trecho(v, a, b), "o teste exato recusa");
        assert!(sobre_o_trecho_com_folga(v, a, b), "a folga de 2 µm aceita");
        assert!(sobre_o_trecho_com_folga(b, a, b));
        assert!(
            !sobre_o_trecho_com_folga([150_000, 150_010], a, b),
            "10 µm fora não é sobre"
        );
        assert!(
            !sobre_o_trecho_com_folga([322_010, 322_010], a, b),
            "depois da ponta não é sobre"
        );
    }
    use crate::realista::texturas::FonteTextura;

    #[test]
    fn malha_montada_nao_guarda_folga_de_memoria() {
        // 100 triângulos sem vértice repetido: 300 posições e 100 triângulos.
        let sopa: Vec<_> = (0..100)
            .map(|i| {
                let x = i as f64;
                (
                    [[x, 0.0, 0.0], [x, 1.0, 0.0], [x, 0.0, 1.0]],
                    [255, 255, 255, 255],
                    0,
                )
            })
            .collect();
        let m = MalhaMundo::de_sopa_com_aparencia(sopa);
        assert_eq!(m.triangulos.len(), 100);
        assert_eq!(m.posicoes.capacity(), m.posicoes.len());
        assert_eq!(m.triangulos.capacity(), m.triangulos.len());
    }

    /// A forma de antes, para provar que a nova dá o mesmo: junta a sopa numa lista, alinha a lista
    /// de UV e só depois solda. É a cópia do `de_sopa_com_uvs` e do `de_sopa_alinhada` de antes.
    fn montagem_antiga(sopa: Vec<TrianguloDeSopa>) -> MalhaMundo {
        let mut lista: Vec<([V3; 3], [u8; 4], IdAparencia)> = Vec::new();
        let mut uvs: Option<Vec<[[f32; 2]; 3]>> = None;
        for (tri, cor, aparencia, uv) in sopa {
            if uv.is_some() {
                uvs.get_or_insert_with(|| vec![[[0.0; 2]; 3]; lista.len()]);
            }
            if let Some(l) = uvs.as_mut() {
                l.push(uv.unwrap_or([[0.0; 2]; 3]));
            }
            lista.push((tri, cor, aparencia));
        }
        let mut m = MalhaMundo::default();
        let mut indice: HashMap<[i64; 3], u32> = HashMap::new();
        let mut normais: Vec<V3> = Vec::new();
        for (i, (tri, cor, aparencia)) in lista.into_iter().enumerate() {
            if tri.iter().any(|p| p.iter().any(|c| !c.is_finite())) {
                continue;
            }
            let n = cruz(subtrair(tri[1], tri[0]), subtrair(tri[2], tri[0]));
            if dot(n, n) < 1e-12 {
                continue;
            }
            let mut ids = [0u32; 3];
            for (k, p) in tri.iter().enumerate() {
                let chave = [
                    (p[0] * 1000.0).round() as i64,
                    (p[1] * 1000.0).round() as i64,
                    (p[2] * 1000.0).round() as i64,
                ];
                ids[k] = *indice.entry(chave).or_insert_with(|| {
                    m.posicoes.push(*p);
                    (m.posicoes.len() - 1) as u32
                });
            }
            if ids[0] == ids[1] || ids[1] == ids[2] || ids[0] == ids[2] {
                continue;
            }
            m.triangulos.push(ids);
            m.cores.push(cor);
            m.aparencias.push(aparencia);
            if let Some(l) = uvs.as_ref() {
                m.uvs.push(l.get(i).copied().unwrap_or([[0.0; 2]; 3]));
            }
            normais.push(normalizar(n));
        }
        if m.aparencias.iter().all(|a| *a == 0) {
            m.aparencias.clear();
        }
        m.arestas = arestas_de(&m.triangulos, &normais);
        m.enxugar();
        m
    }

    /// Confere que a montagem nova dá a mesma malha da forma de antes, inteira (`==`), e devolve a
    /// malha nova para o teste olhar o resto.
    fn igual_a_montagem_antiga(sopa: Vec<TrianguloDeSopa>) -> MalhaMundo {
        let antiga = montagem_antiga(sopa.clone());
        let nova = MalhaMundo::de_sopa_com_uvs(sopa);
        assert_eq!(nova, antiga);
        nova
    }

    const COR_DO_TESTE: [u8; 4] = [200, 100, 50, 255];
    const UV_DO_TESTE: [[f32; 2]; 3] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
    const ZEROS_UV: [[f32; 2]; 3] = [[0.0; 2]; 3];

    #[test]
    fn montador_conta_so_os_triangulos_aceitos() {
        let mut montador = MontadorDeMalha {
            malha: MalhaMundo::default(),
            indice: HashMap::new(),
            normais: Vec::new(),
            com_uvs: false,
        };
        let bom = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
        let degenerado = [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        montador.empurrar(bom, COR_DO_TESTE, 0, None);
        montador.empurrar(degenerado, COR_DO_TESTE, 0, Some(UV_DO_TESTE));
        assert_eq!(montador.triangulos(), 1, "o degenerado cai e não conta");
        let outro = [[20.0, 0.0, 0.0], [30.0, 0.0, 0.0], [20.0, 10.0, 0.0]];
        montador.empurrar(outro, COR_DO_TESTE, 0, None);
        assert_eq!(montador.triangulos(), 2);
    }

    #[test]
    fn montagem_igual_a_antiga_na_sopa_vazia() {
        let m = igual_a_montagem_antiga(Vec::new());
        assert!(m.triangulos.is_empty());
        assert!(m.uvs.is_empty());
    }

    #[test]
    fn montagem_igual_a_antiga_com_um_triangulo_sem_uv() {
        let t = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
        let m = igual_a_montagem_antiga(vec![(t, COR_DO_TESTE, 0, None)]);
        assert_eq!(m.triangulos.len(), 1);
        assert!(
            m.uvs.is_empty(),
            "sem nenhum UV, a malha não tem lista de UV"
        );
    }

    #[test]
    fn montagem_igual_a_antiga_so_o_segundo_com_uv() {
        let t = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
        let u = [[0.0, 0.0, 5.0], [10.0, 0.0, 5.0], [0.0, 10.0, 5.0]];
        let m = igual_a_montagem_antiga(vec![
            (t, COR_DO_TESTE, 0, None),
            (u, COR_DO_TESTE, 0, Some(UV_DO_TESTE)),
        ]);
        assert_eq!(m.uvs, vec![ZEROS_UV, UV_DO_TESTE]);
    }

    #[test]
    fn montagem_igual_a_antiga_primeiro_com_uv_e_segundo_sem() {
        let t = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
        let u = [[0.0, 0.0, 5.0], [10.0, 0.0, 5.0], [0.0, 10.0, 5.0]];
        let m = igual_a_montagem_antiga(vec![
            (t, COR_DO_TESTE, 0, Some(UV_DO_TESTE)),
            (u, COR_DO_TESTE, 0, None),
        ]);
        assert_eq!(m.uvs, vec![UV_DO_TESTE, ZEROS_UV]);
    }

    #[test]
    fn montagem_igual_a_antiga_degenerado_com_uv_antes_de_um_bom_sem_uv() {
        // O degenerado (dois pontos iguais) tem UV e é descartado. A malha continua com lista de UV
        // (um zero para o triângulo bom), como antes: o UV conta mesmo quando o triângulo cai.
        let degenerado = [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        let bom = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
        let m = igual_a_montagem_antiga(vec![
            (degenerado, COR_DO_TESTE, 0, Some(UV_DO_TESTE)),
            (bom, COR_DO_TESTE, 0, None),
        ]);
        assert_eq!(m.triangulos.len(), 1);
        assert_eq!(m.uvs, vec![ZEROS_UV]);
    }

    #[test]
    fn montagem_igual_a_antiga_com_ponto_nan_no_meio() {
        let bom = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
        let nan = [[0.0, 0.0, 0.0], [f64::NAN, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let outro = [[20.0, 0.0, 0.0], [30.0, 0.0, 0.0], [20.0, 10.0, 0.0]];
        let m = igual_a_montagem_antiga(vec![
            (bom, COR_DO_TESTE, 0, None),
            (nan, COR_DO_TESTE, 0, Some(UV_DO_TESTE)),
            (outro, COR_DO_TESTE, 0, None),
        ]);
        assert_eq!(m.triangulos.len(), 2);
        assert_eq!(m.uvs, vec![ZEROS_UV, ZEROS_UV]);
    }

    #[test]
    fn montagem_canto_soldado_descartado_mantem_pontos_e_uv_zerado() {
        // O primeiro triângulo tem um canto a 0,0004 mm da origem: ele solda no mesmo ponto, vira
        // degenerado e cai. Os pontos que ele já pôs em `posicoes` ficam, e o UV dele conta.
        let caido = [[0.0, 0.0, 0.0], [0.0004, 0.0, 0.0], [0.0, 100.0, 0.0]];
        let bom = [[20.0, 0.0, 0.0], [30.0, 0.0, 0.0], [20.0, 10.0, 0.0]];
        let m = igual_a_montagem_antiga(vec![
            (caido, COR_DO_TESTE, 0, Some(UV_DO_TESTE)),
            (bom, COR_DO_TESTE, 0, None),
        ]);
        assert_eq!(m.triangulos.len(), 1);
        assert_eq!(m.uvs, vec![ZEROS_UV]);
        assert_eq!(
            &m.posicoes[..2],
            &[[0.0, 0.0, 0.0], [0.0, 100.0, 0.0]],
            "os pontos do descartado continuam em posicoes"
        );
        assert_eq!(m.posicoes.len(), 5);
    }

    #[test]
    fn montagem_solda_pontos_a_0_0004_mm_e_nao_solda_a_0_002_mm() {
        let a = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
        let b_perto = [[0.0004, 0.0, 0.0], [0.0, 10.0, 1.0], [10.0, 0.0, 1.0]];
        let b_longe = [[0.002, 0.0, 0.0], [0.0, 10.0, 1.0], [10.0, 0.0, 1.0]];

        let soldada = igual_a_montagem_antiga(vec![
            (a, COR_DO_TESTE, 0, None),
            (b_perto, COR_DO_TESTE, 0, None),
        ]);
        assert_eq!(soldada.triangulos.len(), 2);
        assert_eq!(
            soldada.posicoes.len(),
            5,
            "0,0004 mm solda com o ponto da origem"
        );

        let separada = igual_a_montagem_antiga(vec![
            (a, COR_DO_TESTE, 0, None),
            (b_longe, COR_DO_TESTE, 0, None),
        ]);
        assert_eq!(separada.posicoes.len(), 6, "0,002 mm não solda");
    }

    #[test]
    fn montagem_igual_a_antiga_numa_grade_com_repetidos_degenerados_cor_aparencia_e_uv() {
        // Xorshift de semente fixa: cada coordenada é um inteiro de 0 a 9 mm, então há muitos pontos
        // repetidos e triângulos degenerados. Um em cada três leva UV.
        fn sorteio(estado: &mut u64) -> u64 {
            let mut x = *estado;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            *estado = x;
            x
        }
        let mut estado: u64 = 0x2545_F491_4F6C_DD1D;
        let mut sopa: Vec<TrianguloDeSopa> = Vec::new();
        for i in 0..500 {
            let mut t = [[0.0f64; 3]; 3];
            for p in t.iter_mut() {
                for c in p.iter_mut() {
                    *c = (sorteio(&mut estado) % 10) as f64;
                }
            }
            let cor = [0; 4].map(|_| sorteio(&mut estado) as u8);
            let aparencia = (sorteio(&mut estado) % 4) as IdAparencia;
            let uv = if i % 3 == 0 {
                let mut u = [[0.0f32; 2]; 3];
                for p in u.iter_mut() {
                    for c in p.iter_mut() {
                        *c = (sorteio(&mut estado) % 1000) as f32 / 1000.0;
                    }
                }
                Some(u)
            } else {
                None
            };
            sopa.push((t, cor, aparencia, uv));
        }
        let m = igual_a_montagem_antiga(sopa);
        assert!(
            m.triangulos.len() > 100,
            "sobrou pouco triângulo: {}",
            m.triangulos.len()
        );
        assert_eq!(m.uvs.len(), m.triangulos.len());
    }

    #[test]
    fn aco_casa_como_palavra_inteira_no_meio_e_no_fim_do_nome() {
        let metal = |nome: &str| {
            matches!(
                padrao_pelo_nome(nome, [128; 3]),
                Some((PadraoMaterial::MetalEscovado { .. }, true))
            )
        };
        assert!(metal("Aço"));
        assert!(metal("Puxador Aço"));
        assert!(metal("Aço escovado 2 mm"));
        assert!(metal("Chapa de aço-carbono"));
        // Sem a palavra inteira, "aço" dentro de outra não vira metal.
        assert!(!metal("Espaço vazio"));
        assert!(!metal("Braço"));
    }

    #[test]
    fn caixa_tem_oito_vertices_doze_triangulos_doze_arestas() {
        let m = MalhaMundo::caixa_orientada(
            &Transformacao::identidade(),
            100.0,
            50.0,
            18.0,
            [1, 2, 3, 255],
        );
        assert_eq!(m.posicoes.len(), 8);
        assert_eq!(m.triangulos.len(), 12);
        assert_eq!(m.arestas.len(), 12);
        let c = m.caixa();
        assert_eq!(c.min, [0.0, 0.0, 0.0]);
        assert_eq!(c.max, [100.0, 50.0, 18.0]);
    }

    #[test]
    fn caixa_respeita_a_transformacao() {
        let t = Transformacao::rotacao_z(90.0).com_translacao(1000.0, 0.0, 0.0);
        let m = MalhaMundo::caixa_orientada(&t, 100.0, 50.0, 18.0, [0, 0, 0, 255]);
        let c = m.caixa();
        // Rotação de 90° em Z: x local vira y do mundo, y local vira -x.
        assert!((c.min[0] - 950.0).abs() < 1e-9 && (c.max[0] - 1000.0).abs() < 1e-9);
        assert!((c.max[1] - 100.0).abs() < 1e-9);
    }

    #[test]
    fn normais_da_caixa_apontam_para_fora_ou_dentro_de_forma_consistente() {
        let m = MalhaMundo::caixa_orientada(&Transformacao::identidade(), 10.0, 10.0, 10.0, [0; 4]);
        let centro = [5.0, 5.0, 5.0];
        let sinais: Vec<bool> = (0..12)
            .map(|i| {
                let v = m.vertices_do_triangulo(i);
                dot(m.normal_do_triangulo(i), subtrair(v[0], centro)) > 0.0
            })
            .collect();
        assert!(sinais.iter().all(|s| *s), "todas para fora: {sinais:?}");
    }

    #[test]
    fn sopa_de_um_cubo_acha_so_as_doze_arestas() {
        let c = MalhaMundo::caixa_orientada(&Transformacao::identidade(), 10.0, 10.0, 10.0, [9; 4]);
        let sopa: Vec<_> = (0..12)
            .map(|i| (c.vertices_do_triangulo(i), [9; 4]))
            .collect();
        let m = MalhaMundo::de_sopa(sopa);
        assert_eq!(m.posicoes.len(), 8);
        assert_eq!(m.triangulos.len(), 12);
        // As diagonais das faces são planas (não aparecem); sobram as 12 arestas do cubo.
        assert_eq!(m.arestas.len(), 12);
    }

    #[test]
    fn sopa_ignora_triangulo_degenerado() {
        let m = MalhaMundo::de_sopa([
            ([[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]], [0; 4]),
            ([[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], [0; 4]),
        ]);
        assert_eq!(m.triangulos.len(), 1);
        // Triângulo solto: as três arestas são de contorno.
        assert_eq!(m.arestas.len(), 3);
    }

    #[test]
    fn ids_comecam_em_um_e_zero_e_nada() {
        let mut cena = CenaVista::vazia();
        let r = ReferenciaObjeto::Decoracao { malha: Id::novo() };
        let id = cena.adicionar(r, "a".into(), MalhaMundo::default());
        assert_eq!(id, 1);
        assert!(cena.objeto(0).is_none());
        assert!(cena.objeto(1).is_some());
        assert!(cena.objeto(2).is_none());
        assert_eq!(cena.id_de(r), Some(1));
    }

    /// Duas caixas soltas (2 corpos) num OBJ só, em centímetros: uma de 10 × 10 × 2 cm em x 0 a
    /// 10 e outra de 10 × 10 × 2 cm em x 20 a 30.
    const DOIS_CORPOS_OBJ: &str = "o par\n\
v 0 0 0\nv 10 0 0\nv 10 10 0\nv 0 10 0\nv 0 0 2\nv 10 0 2\nv 10 10 2\nv 0 10 2\n\
v 20 0 0\nv 30 0 0\nv 30 10 0\nv 20 10 0\nv 20 0 2\nv 30 0 2\nv 30 10 2\nv 20 10 2\n\
f 1 3 2\nf 1 4 3\nf 5 6 7\nf 5 7 8\nf 1 2 6\nf 1 6 5\nf 4 7 3\nf 4 8 7\nf 1 5 8\nf 1 8 4\nf 2 3 7\nf 2 7 6\n\
f 9 11 10\nf 9 12 11\nf 13 14 15\nf 13 15 16\nf 9 10 14\nf 9 14 13\nf 12 15 11\nf 12 16 15\nf 9 13 16\nf 9 16 12\nf 10 11 15\nf 10 15 14\n";

    fn cena_de_dois_corpos(mm_por_unidade: f64) -> CenaImportada {
        use importador::recursos::SemRecursos;
        use importador::{Formato, Opcoes, ler_bytes};
        let opcoes = Opcoes {
            mm_por_unidade_padrao: mm_por_unidade,
            ..Opcoes::default()
        };
        ler_bytes(
            Formato::Obj,
            DOIS_CORPOS_OBJ.as_bytes(),
            &SemRecursos,
            &opcoes,
        )
        .unwrap()
    }

    /// Matriz afim coluna-maior (como as do importador): parte linear por linhas e translação.
    fn afim(linear: [[f64; 3]; 3], t: [f64; 3]) -> [f64; 16] {
        let mut m = [0.0; 16];
        for r in 0..3 {
            for c in 0..3 {
                m[c * 4 + r] = linear[r][c];
            }
            m[12 + r] = t[r];
        }
        m[15] = 1.0;
        m
    }

    /// O modelo de dois corpos de `cena_de_dois_corpos`, repetido em um nó por matriz (mm, sem escala).
    fn cena_com_nos(matrizes: &[[f64; 16]]) -> CenaImportada {
        let mut cena = cena_de_dois_corpos(1.0);
        let modelo = cena.nos[0].clone();
        cena.nos.clear();
        for m in matrizes {
            let mut no = modelo.clone();
            no.matriz_global = *m;
            cena.nos.push(no);
        }
        cena
    }

    const IDENTIDADE_3X3: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    const GIRO_90_Z: [[f64; 3]; 3] = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
    const ESPELHO_X: [[f64; 3]; 3] = [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    const ESCALA_2: [[f64; 3]; 3] = [[2.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, 2.0]];

    #[test]
    fn grupos_achan_a_copia_rigida_e_deixam_de_fora_espelho_escala_e_oculto() {
        let cena = cena_com_nos(&[
            afim(IDENTIDADE_3X3, [0.0; 3]),
            afim(GIRO_90_Z, [1000.0, 0.0, 0.0]),
            afim(ESPELHO_X, [0.0; 3]),
            afim(ESCALA_2, [0.0; 3]),
            afim(IDENTIDADE_3X3, [0.0, 500.0, 0.0]),
        ]);
        let posicao = Transformacao::rotacao_z(30.0).com_translacao(200.0, -50.0, 0.0);
        let ocultas = [ParteDaMalha {
            no: 4,
            corpo: Some(0),
        }];
        let (malha, trechos) =
            malha_da_decoracao(&cena, &posicao, &ocultas, &mut |_, _, _| (0, false));
        assert_eq!(trechos.len(), 5);
        let grupos = grupos_internos(&trechos, &posicao);
        assert_eq!(grupos.len(), 1);
        let grupo = &grupos[0];
        assert_eq!(grupo.base, trechos[0].triangulos);
        assert_eq!(grupo.copias.len(), 1);
        let (faixa, para_a_copia) = &grupo.copias[0];
        assert_eq!(*faixa, trechos[1].triangulos);
        for k in 0..(grupo.base.end - grupo.base.start) {
            let da_base = malha.vertices_do_triangulo((grupo.base.start + k) as usize);
            let da_copia = malha.vertices_do_triangulo((faixa.start + k) as usize);
            for (canto, ponto) in da_base.iter().enumerate() {
                let previsto = para_a_copia.aplicar(*ponto);
                for eixo in 0..3 {
                    assert!(
                        (previsto[eixo] - da_copia[canto][eixo]).abs() < 0.001,
                        "triângulo {k}, canto {canto}, eixo {eixo}: previsto {previsto:?}, na malha {:?}",
                        da_copia[canto]
                    );
                }
            }
        }
    }

    #[test]
    fn escala_uniforme_no_modelo_inteiro_nao_tira_o_grupo() {
        let k = 25.4;
        let escalada = |linear: [[f64; 3]; 3], t: [f64; 3]| {
            afim(linear.map(|l| l.map(|v| v * k)), t.map(|v| v * k))
        };
        let cena = cena_com_nos(&[
            escalada(IDENTIDADE_3X3, [0.0; 3]),
            escalada(GIRO_90_Z, [1000.0, 0.0, 0.0]),
        ]);
        let id = Transformacao::identidade();
        let (_, trechos) = malha_da_decoracao(&cena, &id, &[], &mut |_, _, _| (0, false));
        let grupos = grupos_internos(&trechos, &id);
        assert_eq!(grupos.len(), 1);
        assert_eq!(grupos[0].copias.len(), 1);
    }

    #[test]
    fn no_totalmente_oculto_nao_quebra_a_conta_dos_trechos() {
        let cena = cena_com_nos(&[
            afim(IDENTIDADE_3X3, [0.0; 3]),
            afim(IDENTIDADE_3X3, [0.0, 300.0, 0.0]),
            afim(GIRO_90_Z, [1000.0, 0.0, 0.0]),
        ]);
        let id = Transformacao::identidade();
        let ocultas = [ParteDaMalha { no: 1, corpo: None }];
        let (_, trechos) = malha_da_decoracao(&cena, &id, &ocultas, &mut |_, _, _| (0, false));
        assert_eq!(trechos.len(), 2);
        assert_eq!(trechos[1].triangulos, 24..48);
        let grupos = grupos_internos(&trechos, &id);
        assert_eq!(grupos.len(), 1);
        assert_eq!(grupos[0].copias[0].0, 24..48);
    }

    /// Trecho sintético da malha 0, com 24 triângulos (como a cena de dois corpos) e a matriz dada.
    fn trecho_sintetico(i: usize, matriz: [f64; 16]) -> TrechoDeNo {
        let inicio = (i * 24) as u32;
        TrechoDeNo {
            triangulos: inicio..inicio + 24,
            no: i,
            malha: 0,
            corpos_ocultos: Vec::new(),
            matriz,
        }
    }

    #[test]
    fn copias_de_escalas_diferentes_nao_se_comparam() {
        // 20.000 trechos da mesma malha, cada um com escala 1 + i * 0.001: nenhum grupo e poucos pares.
        let trechos: Vec<TrechoDeNo> = (0..20_000)
            .map(|i| {
                let escala = 1.0 + i as f64 * 0.001;
                let linear = IDENTIDADE_3X3.map(|l| l.map(|v| v * escala));
                trecho_sintetico(i, afim(linear, [0.0; 3]))
            })
            .collect();
        let (grupos, pares) = grupos_internos_e_pares(&trechos, &Transformacao::identidade());
        assert!(grupos.is_empty());
        assert!(pares < 50_000, "pares comparados: {pares}");
    }

    #[test]
    fn copias_rigidas_de_20_mil_formam_um_grupo_so() {
        // Base na identidade; cada cópia gira em z por um ângulo diferente e anda no plano.
        let trechos: Vec<TrechoDeNo> = (0..20_000)
            .map(|i| {
                let a = i as f64 * 0.37;
                let (c, s) = (a.cos(), a.sin());
                let linear = [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]];
                let t = [(i % 100) as f64 * 50.0, (i / 100) as f64 * 50.0, 0.0];
                trecho_sintetico(i, afim(linear, t))
            })
            .collect();
        let (grupos, pares) = grupos_internos_e_pares(&trechos, &Transformacao::identidade());
        assert_eq!(grupos.len(), 1);
        assert_eq!(grupos[0].base, trechos[0].triangulos);
        assert_eq!(grupos[0].copias.len(), 19_999);
        assert!(pares < 200_000, "pares comparados: {pares}");
    }

    #[test]
    fn espelhadas_iguais_formam_grupo_proprio_na_ordem_da_base() {
        let trechos = vec![
            trecho_sintetico(0, afim(ESPELHO_X, [0.0; 3])),
            trecho_sintetico(1, afim(IDENTIDADE_3X3, [0.0; 3])),
            trecho_sintetico(2, afim(ESPELHO_X, [1000.0, 0.0, 0.0])),
            trecho_sintetico(3, afim(IDENTIDADE_3X3, [0.0, 500.0, 0.0])),
        ];
        let grupos = grupos_internos(&trechos, &Transformacao::identidade());
        assert_eq!(grupos.len(), 2);
        assert_eq!(grupos[0].base, trechos[0].triangulos);
        assert_eq!(grupos[0].copias.len(), 1);
        assert_eq!(grupos[0].copias[0].0, trechos[2].triangulos);
        assert_eq!(grupos[1].base, trechos[1].triangulos);
        assert_eq!(grupos[1].copias.len(), 1);
        assert_eq!(grupos[1].copias[0].0, trechos[3].triangulos);
    }

    #[test]
    fn escala_25_4_com_50_giros_forma_um_grupo_de_49_copias() {
        // 50 trechos da mesma malha na escala 25,4, cada um com um giro diferente em z.
        let k = 25.4;
        let trechos: Vec<TrechoDeNo> = (0..50)
            .map(|i| {
                let a = i as f64 * 0.1;
                let (c, s) = (a.cos(), a.sin());
                let linear = [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]].map(|l| l.map(|v| v * k));
                trecho_sintetico(i, afim(linear, [i as f64 * 1000.0, 0.0, 0.0]))
            })
            .collect();
        let grupos = grupos_internos(&trechos, &Transformacao::identidade());
        assert_eq!(grupos.len(), 1);
        assert_eq!(grupos[0].copias.len(), 49);
    }

    /// Projeto com uma decoração por posição dada, todas do mesmo recurso (1 mm por unidade), e o id dele.
    fn projeto_de_decoracoes(posicoes: &[Transformacao]) -> (Projeto, Id<Recurso>) {
        use modelo::Ambiente;
        let mut projeto = Projeto::novo("p");
        let recurso = projeto
            .transacao("decoracoes", |tx| {
                let recurso = tx.inserir(Recurso {
                    hash: "h".into(),
                    extensao: "obj".into(),
                    nome_original: "par.obj".into(),
                });
                let ambiente = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "A".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                for posicao in posicoes {
                    tx.inserir(ObjetoMalha {
                        credito: None,
                        parametrico: None,
                        ambiente,
                        recurso,
                        nome: "par".into(),
                        posicao: *posicao,
                        dicas: None,
                        etiquetas: vec![],
                        partes_ocultas: vec![],
                        mm_por_unidade: Some(1.0),
                        impressoes_das_partes: vec![],
                        quarentena: None,
                        partes_em_quarentena: Vec::new(),
                        impressoes_das_partes_em_quarentena: Vec::new(),
                        liberado_pela_pessoa: false,
                        recurso_original: None,
                        arquivo_original: None,
                        laudo: None,
                    });
                }
                Ok(recurso)
            })
            .unwrap()
            .0;
        (projeto, recurso)
    }

    /// As cenas importadas de um recurso, em 1 mm por unidade.
    fn cenas_do_recurso(recurso: Id<Recurso>, importada: CenaImportada) -> CenasImportadas {
        let mut cenas = CenasImportadas::new();
        cenas.insert(ChaveCena::nova(recurso, Some(1.0)), Arc::new(importada));
        cenas
    }

    /// Modelo de dois nós da mesma malha: a identidade e o giro de 90° em z com translação de 1000 mm.
    fn cena_de_dois_nos() -> CenaImportada {
        cena_com_nos(&[
            afim(IDENTIDADE_3X3, [0.0; 3]),
            afim(GIRO_90_Z, [1000.0, 0.0, 0.0]),
        ])
    }

    #[test]
    fn uma_decoracao_com_copia_interna_tem_grupo_no_caminho_completo() {
        // Decoração girada 30° e deslocada: a cópia (nó 1, triângulos 24..48) é a base (nó 0) girada 90° em z.
        let posicao = Transformacao::rotacao_z(30.0).com_translacao(200.0, -50.0, 0.0);
        let (projeto, recurso) = projeto_de_decoracoes(&[posicao]);
        let cena = CenaVista::montar(&projeto, &cenas_do_recurso(recurso, cena_de_dois_nos()));
        assert_eq!(cena.objetos.len(), 1);
        let objeto = &cena.objetos[0];
        assert_eq!(objeto.grupos_internos.len(), 1);
        let grupo = &objeto.grupos_internos[0];
        assert_eq!(grupo.base, 0..24);
        assert_eq!(grupo.copias.len(), 1);
        let (faixa, para_a_copia) = &grupo.copias[0];
        assert_eq!(*faixa, 24..48);
        for k in 0..24 {
            let da_base = objeto.malha.vertices_do_triangulo(k);
            let da_copia = objeto.malha.vertices_do_triangulo(24 + k);
            for (canto, ponto) in da_base.iter().enumerate() {
                let previsto = para_a_copia.aplicar(*ponto);
                for eixo in 0..3 {
                    assert!(
                        (previsto[eixo] - da_copia[canto][eixo]).abs() < 0.001,
                        "triângulo {k}, canto {canto}, eixo {eixo}: previsto {previsto:?}, na malha {:?}",
                        da_copia[canto]
                    );
                }
            }
        }
    }

    #[test]
    fn duas_decoracoes_do_mesmo_modelo_nao_tem_grupos_internos() {
        let posicoes = [
            Transformacao::translacao(0.0, 0.0, 0.0),
            Transformacao::translacao(1000.0, 0.0, 0.0),
        ];
        let (projeto, recurso) = projeto_de_decoracoes(&posicoes);
        let cena = CenaVista::montar(&projeto, &cenas_do_recurso(recurso, cena_de_dois_nos()));
        assert_eq!(cena.objetos.len(), 2);
        assert!(cena.objetos.iter().all(|o| o.grupos_internos.is_empty()));
    }

    #[test]
    fn decoracao_unica_com_dois_nos_tem_duas_pecas_na_ordem_dos_nos() {
        let (projeto, recurso) = projeto_de_decoracoes(&[Transformacao::identidade()]);
        let cena = CenaVista::montar(&projeto, &cenas_do_recurso(recurso, cena_de_dois_nos()));
        assert_eq!(cena.objetos.len(), 1);
        let faixas: Vec<Range<u32>> = cena.objetos[0]
            .pecas
            .iter()
            .map(|p| p.triangulos.clone())
            .collect();
        assert_eq!(faixas, vec![0..24, 24..48]);
    }

    #[test]
    fn duas_copias_do_mesmo_modelo_dividem_a_mesma_lista_de_pecas() {
        let posicoes = [
            Transformacao::translacao(0.0, 0.0, 0.0),
            Transformacao::translacao(1000.0, 0.0, 0.0),
        ];
        let (projeto, recurso) = projeto_de_decoracoes(&posicoes);
        let cena = CenaVista::montar(&projeto, &cenas_do_recurso(recurso, cena_de_dois_nos()));
        assert_eq!(cena.objetos.len(), 2);
        assert_eq!(cena.objetos[0].pecas.len(), 2);
        assert!(Arc::ptr_eq(&cena.objetos[0].pecas, &cena.objetos[1].pecas));
    }

    #[test]
    fn nome_da_peca_sobe_pelo_pai_e_termina_com_ciclo_de_pais() {
        let mut c = cena_com_nos(&[
            afim(IDENTIDADE_3X3, [0.0; 3]),
            afim(IDENTIDADE_3X3, [0.0; 3]),
        ]);
        c.nos[0].nome = Some(" Casa ".into());
        c.nos[1].nome = None;
        c.nos[1].pai = Some(0);
        assert_eq!(nome_da_peca(&c, 1), "Casa");
        // Nome só com espaços não conta: sobe pelo pai.
        c.nos[1].nome = Some("  ".into());
        assert_eq!(nome_da_peca(&c, 1), "Casa");
        c.nos[1].nome = Some("Cortina".into());
        assert_eq!(nome_da_peca(&c, 1), "Cortina");
        // Ciclo de pais sem nome: vazio, e a função termina.
        c.nos[0].nome = None;
        c.nos[0].pai = Some(1);
        c.nos[1].nome = None;
        assert_eq!(nome_da_peca(&c, 1), "");
        // Índice que não existe: vazio.
        assert_eq!(nome_da_peca(&c, 99), "");
    }

    #[test]
    fn mesmo_traco_e_sinal_com_forma_diferente_nao_se_comparam() {
        // 20.000 escalas não uniformes diag(√(1+d), √(1-d), 1), com d = i * 0.00004: o traço de G é
        // sempre 3 e o sinal do determinante é o mesmo; só a forma muda. Nenhum grupo, e poucos pares.
        let trechos: Vec<TrechoDeNo> = (0..20_000)
            .map(|i| {
                let d = i as f64 * 0.00004;
                let linear = [
                    [(1.0 + d).sqrt(), 0.0, 0.0],
                    [0.0, (1.0 - d).sqrt(), 0.0],
                    [0.0, 0.0, 1.0],
                ];
                trecho_sintetico(i, afim(linear, [0.0; 3]))
            })
            .collect();
        let (grupos, pares) = grupos_internos_e_pares(&trechos, &Transformacao::identidade());
        assert!(grupos.is_empty());
        assert!(pares < 50_000, "pares comparados: {pares}");
    }

    #[test]
    fn transformada_e_deslocar_tiram_os_grupos_internos() {
        let sopa = MalhaMundo::de_sopa(vec![
            (
                [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]],
                [200, 100, 50, 255],
            ),
            (
                [[20.0, 0.0, 0.0], [30.0, 0.0, 0.0], [20.0, 10.0, 0.0]],
                [200, 100, 50, 255],
            ),
        ]);
        let grupo = GrupoInterno {
            base: 0..1,
            copias: vec![(1..2, Transformacao::translacao(20.0, 0.0, 0.0))],
        };
        let mut cena = CenaVista::vazia();
        cena.adicionar_decoracao_unica(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "Peça".to_string(),
            sopa,
            &Transformacao::identidade(),
            vec![grupo.clone()],
        );
        assert_eq!(cena.objetos[0].grupos_internos, vec![grupo]);
        let nova = cena.transformada(&Transformacao::translacao(1.0, 0.0, 0.0));
        assert!(nova.objetos[0].grupos_internos.is_empty());
        cena.deslocar_objetos(&[1], [1.0, 0.0, 0.0]);
        assert!(cena.objetos[0].grupos_internos.is_empty());
    }

    #[test]
    fn partes_ocultas_tiram_so_o_corpo_ou_o_no() {
        let cena = cena_de_dois_corpos(10.0);
        assert_eq!(cena.nos.len(), 1);
        assert_eq!(cena.nos[0].corpos.len(), 2);
        let id = Transformacao::identidade();
        let (inteira, _) = malha_da_decoracao(&cena, &id, &[], &mut |_, _, _| (0, false));
        assert_eq!(inteira.triangulos.len(), 24);
        // OBJ é Y para cima: o y do arquivo vira z, e o z do arquivo vira -y.
        assert_eq!(inteira.caixa().max, [300.0, 0.0, 100.0]);

        let (sem_o_primeiro, _) = malha_da_decoracao(
            &cena,
            &id,
            &[ParteDaMalha {
                no: 0,
                corpo: Some(0),
            }],
            &mut |_, _, _| (0, false),
        );
        assert_eq!(sem_o_primeiro.triangulos.len(), 12);
        // A caixa (e portanto a seleção e a fita) só enxerga o corpo que sobrou.
        assert_eq!(sem_o_primeiro.caixa().min, [200.0, -20.0, 0.0]);

        let (sem_o_no, _) = malha_da_decoracao(
            &cena,
            &id,
            &[ParteDaMalha { no: 0, corpo: None }],
            &mut |_, _, _| (0, false),
        );
        assert!(sem_o_no.triangulos.is_empty());

        // Índices que não existem não escondem nada.
        let (sem_efeito, _) = malha_da_decoracao(
            &cena,
            &id,
            &[
                ParteDaMalha { no: 9, corpo: None },
                ParteDaMalha {
                    no: 0,
                    corpo: Some(7),
                },
            ],
            &mut |_, _, _| (0, false),
        );
        assert_eq!(sem_efeito.triangulos.len(), 24);
    }

    #[test]
    fn montar_usa_a_cena_da_unidade_do_objeto_e_as_partes_ocultas() {
        use modelo::{Ambiente, Recurso};
        let mut projeto = Projeto::novo("p");
        let (malha, recurso) = projeto
            .transacao("malha", |tx| {
                let recurso = tx.inserir(Recurso {
                    hash: "h".into(),
                    extensao: "obj".into(),
                    nome_original: "par.obj".into(),
                });
                let ambiente = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "A".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                let malha = tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso,
                    nome: "par".into(),
                    posicao: Transformacao::identidade(),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![ParteDaMalha {
                        no: 0,
                        corpo: Some(1),
                    }],
                    mm_por_unidade: Some(25.4),
                    impressoes_das_partes: vec![],
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                });
                Ok((malha, recurso))
            })
            .unwrap()
            .0;
        let mut cenas = CenasImportadas::new();
        // Só existe a cena de outra unidade: o objeto não a usa.
        cenas.insert(
            ChaveCena::nova(recurso, None),
            Arc::new(cena_de_dois_corpos(10.0)),
        );
        assert!(CenaVista::montar(&projeto, &cenas).objetos.is_empty());
        cenas.insert(
            ChaveCena::nova(recurso, Some(25.4)),
            Arc::new(cena_de_dois_corpos(25.4)),
        );
        let cena = CenaVista::montar(&projeto, &cenas);
        assert_eq!(cena.objetos.len(), 1);
        assert_eq!(
            cena.objetos[0].referencia,
            ReferenciaObjeto::Decoracao { malha }
        );
        // Polegadas: o corpo 0 tem 10 pol = 254 mm; o corpo 1 está oculto.
        assert_eq!(cena.objetos[0].malha.triangulos.len(), 12);
        assert!((cena.objetos[0].caixa.max[0] - 254.0).abs() < 1e-9);
        // A decoração também entra na tabela de aparências, com um índice por triângulo que
        // sobrou (o corpo oculto não deixa índice para trás).
        assert_eq!(cena.aparencias.len(), 1);
        assert_eq!(cena.aparencias[0].nome, "Decoração");
        assert_eq!(cena.objetos[0].malha.aparencias, vec![1; 12]);
    }

    /// Monta um projeto com um objeto de malha que esconde o corpo 1 da cena de dois corpos (em
    /// cm), com as impressões dadas, e devolve quantos triângulos a decoração mostra.
    fn triangulos_mostrados(impressoes: Vec<ImpressaoDaParte>) -> usize {
        use modelo::{Ambiente, Recurso};
        let mut projeto = Projeto::novo("p");
        let recurso = projeto
            .transacao("malha", |tx| {
                let recurso = tx.inserir(Recurso {
                    hash: "h".into(),
                    extensao: "obj".into(),
                    nome_original: "par.obj".into(),
                });
                let ambiente = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "A".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso,
                    nome: "par".into(),
                    posicao: Transformacao::identidade(),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![ParteDaMalha {
                        no: 0,
                        corpo: Some(1),
                    }],
                    mm_por_unidade: Some(10.0),
                    impressoes_das_partes: impressoes,
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                });
                Ok(recurso)
            })
            .unwrap()
            .0;
        let mut cenas = CenasImportadas::new();
        cenas.insert(
            ChaveCena::nova(recurso, Some(10.0)),
            Arc::new(cena_de_dois_corpos(10.0)),
        );
        CenaVista::montar(&projeto, &cenas).objetos[0]
            .malha
            .triangulos
            .len()
    }

    /// R3: a impressão da parte (triângulos e caixa) dá a prova de que o índice gravado ainda
    /// aponta para a mesma peça. Se não bate, a parte NÃO se esconde (melhor mostrar duplicado
    /// do que sumir com outra peça).
    #[test]
    fn parte_oculta_com_impressao_que_nao_bate_fica_a_mostra() {
        let cena = cena_de_dois_corpos(10.0);
        let parte = ParteDaMalha {
            no: 0,
            corpo: Some(1),
        };
        let boa = impressao_da_parte(&cena, parte).unwrap();
        assert_eq!(boa.triangulos, 12);
        // O corpo 1 vai de x = 200 a 300 mm (y do arquivo para cima: z de 0 a 100).
        assert_eq!(
            boa.caixa,
            Some([2000, -200, 0, 3000, 0, 1000]),
            "décimos de mm: x 200 a 300, y -20 a 0, z 0 a 100"
        );
        assert!(impressao_confere(&cena, &boa));
        // Sem impressão (projeto antigo): esconde como sempre.
        assert_eq!(triangulos_mostrados(vec![]), 12);
        // Com a impressão certa: esconde.
        assert_eq!(triangulos_mostrados(vec![boa.clone()]), 12);
        // Número de triângulos diferente: o índice pode apontar para outra peça.
        let outra_contagem = ImpressaoDaParte {
            triangulos: 11,
            ..boa.clone()
        };
        assert!(!impressao_confere(&cena, &outra_contagem));
        assert_eq!(triangulos_mostrados(vec![outra_contagem]), 24);
        // Mesma contagem, caixa em outro lugar (2 mm): também não bate.
        let caixa_deslocada = ImpressaoDaParte {
            caixa: boa.caixa.map(|c| c.map(|v| v + 20)),
            ..boa.clone()
        };
        assert_eq!(triangulos_mostrados(vec![caixa_deslocada]), 24);
        // Folga de um décimo de mm, para o arredondamento.
        let arredondada = ImpressaoDaParte {
            caixa: boa.caixa.map(|c| c.map(|v| v + 1)),
            ..boa.clone()
        };
        assert_eq!(triangulos_mostrados(vec![arredondada]), 12);
        // Impressão de uma parte que nem existe mais.
        let parte_sumida = ImpressaoDaParte {
            parte: ParteDaMalha {
                no: 0,
                corpo: Some(9),
            },
            ..boa
        };
        assert!(!impressao_confere(&cena, &parte_sumida));
    }

    #[test]
    fn partes_ocultas_validas_separa_as_que_conferem() {
        let cena = cena_de_dois_corpos(10.0);
        let corpo = |c| ParteDaMalha {
            no: 0,
            corpo: Some(c),
        };
        let objeto = |impressoes: Vec<ImpressaoDaParte>| ObjetoMalha {
            credito: None,
            parametrico: None,
            ambiente: Id::novo(),
            recurso: Id::novo(),
            nome: "x".into(),
            posicao: Transformacao::identidade(),
            dicas: None,
            etiquetas: vec![],
            partes_ocultas: vec![corpo(0), corpo(1)],
            mm_por_unidade: Some(10.0),
            impressoes_das_partes: impressoes,
            quarentena: None,
            partes_em_quarentena: Vec::new(),
            impressoes_das_partes_em_quarentena: Vec::new(),
            liberado_pela_pessoa: false,
            recurso_original: None,
            arquivo_original: None,
            laudo: None,
        };
        let boa0 = impressao_da_parte(&cena, corpo(0)).unwrap();
        let adulterada1 = ImpressaoDaParte {
            triangulos: 99,
            ..impressao_da_parte(&cena, corpo(1)).unwrap()
        };
        let p = partes_ocultas_validas(&cena, &objeto(vec![boa0, adulterada1]));
        assert_eq!(p.validas, vec![corpo(0)]);
        assert_eq!(p.que_nao_conferem, vec![corpo(1)]);
        // Sem impressões: nenhuma é suspeita.
        let p = partes_ocultas_validas(&cena, &objeto(vec![]));
        assert_eq!(p.validas.len(), 2);
        assert!(p.que_nao_conferem.is_empty());
    }

    #[test]
    fn chave_de_cena_distingue_unidades() {
        let r = Id::<Recurso>::novo();
        assert_eq!(ChaveCena::nova(r, None), ChaveCena::nova(r, None));
        assert_ne!(ChaveCena::nova(r, None), ChaveCena::nova(r, Some(10.0)));
        assert_ne!(
            ChaveCena::nova(r, Some(10.0)),
            ChaveCena::nova(r, Some(25.4))
        );
        assert_eq!(ChaveCena::nova(r, Some(25.4)).mm_por_unidade(), Some(25.4));
    }

    #[test]
    fn partes_da_importada_separa_os_corpos_e_a_rotacao_do_eixo_tem_determinante_um() {
        let cena = cena_de_dois_corpos(10.0);
        let partes = partes_da_importada(&cena);
        assert_eq!(partes.len(), 2);
        assert_eq!(
            partes[1].parte,
            ParteDaMalha {
                no: 0,
                corpo: Some(1)
            }
        );
        assert_eq!(partes[1].malha.caixa().min, [200.0, -20.0, 0.0]);
        // OBJ é Y para cima: a rotação leva (x, y, z) a (x, -z, y).
        let r = rotacao_do_eixo_para_cima(&cena);
        let t = Transformacao {
            translacao: [0.0; 3],
            rotacao: r,
        };
        assert!(t.e_rotacao());
        assert_eq!(t.aplicar_vetor([0.0, 1.0, 0.0]), [0.0, 0.0, 1.0]);
        assert_eq!(t.aplicar_vetor([0.0, 0.0, 1.0]), [0.0, -1.0, 0.0]);
    }

    #[test]
    fn malha_sem_aparencias_vale_zero_e_com_aparencia_marca_todos_os_triangulos() {
        let m = MalhaMundo::caixa_orientada(&Transformacao::identidade(), 1.0, 1.0, 1.0, [0; 4]);
        assert!(m.aparencias.is_empty());
        assert_eq!(m.aparencia_do_triangulo(5), 0);
        let m = m.com_aparencia(3);
        assert_eq!(m.aparencias, vec![3; 12]);
        assert_eq!(m.aparencia_do_triangulo(11), 3);
        assert_eq!(m.aparencia_do_triangulo(12), 0);
    }

    #[test]
    fn tabela_de_aparencias_comeca_em_um_e_zero_e_nada() {
        let mut cena = CenaVista::vazia();
        assert!(cena.aparencia(0).is_none());
        let a = cena.adicionar_aparencia(Aparencia::opaca("inox", [180, 180, 185], 0.3, 1.0));
        let b = cena.adicionar_aparencia(Aparencia::opaca("mdf", [240, 240, 235], 0.55, 0.0));
        assert_eq!((a, b), (1, 2));
        assert_eq!(cena.aparencia(1).map(|x| x.metalico), Some(1.0));
        assert_eq!(cena.aparencia(2).map(|x| x.nome.as_str()), Some("mdf"));
        assert!(cena.aparencia(3).is_none());
    }

    #[test]
    fn aparencia_opaca_limita_rugosidade_e_metalico() {
        let a = Aparencia::opaca("x", [1, 2, 3], 1.7, -0.5);
        assert_eq!((a.rugosidade, a.metalico), (1.0, 0.0));
        assert_eq!(a.cor_base, [1, 2, 3, 255]);
        assert!(a.textura_cor.is_none() && a.veio.is_none());
    }

    #[test]
    fn sopa_guarda_a_aparencia_por_triangulo_e_descarta_a_lista_quando_tudo_e_zero() {
        let tri_a = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let tri_b = [[0.0; 3], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let m = MalhaMundo::de_sopa_com_aparencia([(tri_a, [1; 4], 2), (tri_b, [1; 4], 0)]);
        assert_eq!(m.aparencias, vec![2, 0]);
        let m = MalhaMundo::de_sopa_com_aparencia([(tri_a, [1; 4], 0), (tri_b, [1; 4], 0)]);
        assert!(m.aparencias.is_empty());
    }

    fn projeto_de_duas_chapas() -> Projeto {
        use modelo::{Ambiente, Fitas, Medida, Movel, Origem, Papel, Projeto, TipoMaterial, Veio};
        let mm = |v: i32| Medida::de_decimos(v * 10);
        let mut projeto = Projeto::novo("Teste");
        projeto
            .transacao("Montar", |tx| {
                let material = tx.inserir(Material {
                    nome: "MDF".into(),
                    codigo: "MDF".into(),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: TipoMaterial::Chapa {
                        espessura: mm(18),
                        comprimento: mm(2750),
                        largura: mm(1850),
                        tem_veio: false,
                        refilo: mm(0),
                    },
                    cor: Some([200, 160, 110]),
                    textura: None,
                    aparencia: None,
                });
                let ambiente = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                let movel = tx.inserir(Movel {
                    proximo_numero_peca: 1,
                    ambiente,
                    nome: "Móvel".into(),
                    posicao: Transformacao::identidade(),
                    receita: None,
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    bancada: None,
                });
                for _ in 0..2 {
                    tx.inserir(Chapa {
                        numero: 0,
                        movel,
                        nome: None,
                        origem: Origem::Manual,
                        papel: Papel::Outro("Teste".into()),
                        comprimento: mm(800),
                        largura: mm(500),
                        espessura: mm(18),
                        material,
                        veio: Veio::Indiferente,
                        fitas: Fitas::default(),
                        usinagens: vec![],
                        posicao: Transformacao::identidade(),
                        etiquetas: vec![],
                    });
                }
                Ok(())
            })
            .expect("montar");
        projeto
    }

    #[test]
    fn chapas_do_mesmo_material_dividem_uma_aparencia_com_a_cor_e_a_rugosidade_do_mdf() {
        let cena = CenaVista::montar(&projeto_de_duas_chapas(), &CenasImportadas::new());
        assert_eq!(cena.objetos.len(), 2);
        assert_eq!(cena.aparencias.len(), 1);
        let a = &cena.aparencias[0];
        assert_eq!(a.nome, "MDF");
        assert_eq!(a.cor_base, [200, 160, 110, 255]);
        assert_eq!((a.rugosidade, a.metalico), (RUGOSIDADE_PADRAO_CHAPA, 0.0));
        for o in &cena.objetos {
            assert_eq!(o.malha.aparencias, vec![1; 12]);
            // A cor por triângulo continua a mesma de antes (os outros modos não mudam).
            assert!(o.malha.cores.iter().all(|c| *c == [200, 160, 110, 255]));
        }
    }

    /// Uma chapa de 800 x 500 x 18 mm (veio `veio`, fita `fita` nas quatro bordas) de um material
    /// com o nome e a aparência dados. Devolve o projeto e o id do recurso de textura do material
    /// (para a foto do catálogo).
    fn projeto_de_uma_chapa(
        veio: Veio,
        nome: &str,
        aparencia: Option<modelo::AparenciaMaterial>,
        com_foto: bool,
        fita: Option<&str>,
    ) -> (Projeto, Id<Recurso>) {
        use modelo::{Ambiente, Fitas, Medida, Movel, Origem, Papel};
        let mm = |v: i32| Medida::de_decimos(v * 10);
        let mut recurso_id = None;
        let mut projeto = Projeto::novo("Teste");
        projeto
            .transacao("Montar", |tx| {
                let recurso = com_foto.then(|| {
                    tx.inserir(Recurso {
                        hash: "ab".repeat(32),
                        extensao: "png".into(),
                        nome_original: "chapa.png".into(),
                    })
                });
                recurso_id = recurso;
                let material = tx.inserir(Material {
                    nome: nome.into(),
                    codigo: "M".into(),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: TipoMaterial::Chapa {
                        espessura: mm(18),
                        comprimento: mm(2750),
                        largura: mm(1850),
                        tem_veio: true,
                        refilo: mm(0),
                    },
                    cor: Some([200, 160, 110]),
                    textura: recurso,
                    aparencia,
                });
                let fita = fita.map(|n| {
                    tx.inserir(Material {
                        nome: n.into(),
                        codigo: "F".into(),
                        revisao: 1,
                        codigos_externos: Default::default(),
                        tipo: TipoMaterial::Fita {
                            largura: mm(22),
                            espessura: mm(1),
                            combina_com: None,
                        },
                        cor: Some([20, 30, 40]),
                        textura: None,
                        aparencia: None,
                    })
                });
                let ambiente = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                    codigo: 0,
                });
                let movel = tx.inserir(Movel {
                    ambiente,
                    nome: "Móvel".into(),
                    posicao: Transformacao::identidade(),
                    receita: None,
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    proximo_numero_peca: 0,
                    bancada: None,
                });
                tx.inserir(Chapa {
                    movel,
                    nome: None,
                    origem: Origem::Manual,
                    papel: Papel::Outro("Teste".into()),
                    comprimento: mm(800),
                    largura: mm(500),
                    espessura: mm(18),
                    material,
                    veio,
                    fitas: Fitas::todas(fita),
                    usinagens: vec![],
                    posicao: Transformacao::identidade(),
                    etiquetas: vec![],
                    numero: 0,
                });
                Ok(())
            })
            .expect("montar");
        (projeto, recurso_id.unwrap_or_else(Id::novo))
    }

    /// O caminho do app (`CenaVista::montar`): um móvel "Balcão" e três malhas importadas, duas
    /// "Cadeira" e uma "Balcão". Os rótulos dos papéis são únicos ("Balcão", "Balcão (2)",
    /// "Cadeira", "Cadeira (2)") e cada decoração é um grupo próprio, nunca o do móvel de mesmo
    /// nome. Se o rótulo voltar a ser o nome, as duas cadeiras viram um grupo só (e a decoração
    /// "Balcão" cai no grupo do móvel).
    #[test]
    fn montar_da_rotulos_unicos_as_decoracoes_de_mesmo_nome() {
        use crate::exportacao::medidas::agrupar;
        use modelo::{Ambiente, Fitas, Medida, Movel, Origem, Papel, Recurso};
        let mm = |v: i32| Medida::de_decimos(v * 10);
        let mut projeto = Projeto::novo("p");
        let recurso = projeto
            .transacao("montar", |tx| {
                let recurso = tx.inserir(Recurso {
                    hash: "h".into(),
                    extensao: "obj".into(),
                    nome_original: "par.obj".into(),
                });
                let material = tx.inserir(Material {
                    nome: "MDF".into(),
                    codigo: "M".into(),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: TipoMaterial::Chapa {
                        espessura: mm(18),
                        comprimento: mm(2750),
                        largura: mm(1850),
                        tem_veio: false,
                        refilo: mm(0),
                    },
                    cor: Some([200, 160, 110]),
                    textura: None,
                    aparencia: None,
                });
                let ambiente = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                let movel = tx.inserir(Movel {
                    ambiente,
                    nome: "Balcão".into(),
                    posicao: Transformacao::identidade(),
                    receita: None,
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    proximo_numero_peca: 0,
                    bancada: None,
                });
                tx.inserir(Chapa {
                    movel,
                    nome: None,
                    origem: Origem::Manual,
                    papel: Papel::Outro("Teste".into()),
                    comprimento: mm(800),
                    largura: mm(500),
                    espessura: mm(18),
                    material,
                    veio: Veio::Indiferente,
                    fitas: Fitas::default(),
                    usinagens: vec![],
                    posicao: Transformacao::identidade(),
                    etiquetas: vec![],
                    numero: 0,
                });
                for (nome, x) in [("Cadeira", 0.0), ("Cadeira", 1000.0), ("Balcão", 2000.0)] {
                    tx.inserir(ObjetoMalha {
                        credito: None,
                        parametrico: None,
                        ambiente,
                        recurso,
                        nome: nome.into(),
                        posicao: Transformacao::translacao(x, -2000.0, 0.0),
                        dicas: None,
                        etiquetas: vec![],
                        partes_ocultas: vec![],
                        mm_por_unidade: Some(10.0),
                        impressoes_das_partes: vec![],
                        quarentena: None,
                        partes_em_quarentena: Vec::new(),
                        impressoes_das_partes_em_quarentena: Vec::new(),
                        liberado_pela_pessoa: false,
                        recurso_original: None,
                        arquivo_original: None,
                        laudo: None,
                    });
                }
                Ok(recurso)
            })
            .unwrap()
            .0;
        let mut cenas = CenasImportadas::new();
        cenas.insert(
            ChaveCena::nova(recurso, Some(10.0)),
            Arc::new(cena_de_dois_corpos(10.0)),
        );
        let cena = CenaVista::montar(&projeto, &cenas);
        let rotulos: Vec<(&str, String)> = cena
            .objetos
            .iter()
            .map(|o| {
                let papel = o.papel.as_ref().expect("todo objeto do app tem papel");
                (o.nome.as_str(), papel.grupo.clone())
            })
            .collect();
        let mut so_rotulos: Vec<&str> = rotulos.iter().map(|(_, r)| r.as_str()).collect();
        so_rotulos.sort();
        assert_eq!(
            so_rotulos,
            ["Balcão", "Balcão (2)", "Cadeira", "Cadeira (2)"],
            "{rotulos:?}"
        );
        // O móvel fica com "Balcão"; a decoração de mesmo nome com "Balcão (2)".
        let do_movel = cena
            .objetos
            .iter()
            .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { .. }))
            .unwrap();
        assert_eq!(do_movel.papel.as_ref().unwrap().grupo, "Balcão");
        // Os grupos: o móvel e três decorações, cada uma com a sua caixa (300 mm de largura).
        let (grupos, grupo_do_id) = agrupar(&cena, &[]);
        assert_eq!(grupos.len(), 4, "{grupos:?}");
        let mut nomes: Vec<&str> = grupos.iter().map(|g| g.nome.as_str()).collect();
        nomes.sort();
        assert_eq!(nomes, ["Balcão", "Balcão (2)", "Cadeira", "Cadeira (2)"]);
        for g in grupos.iter().filter(|g| g.nome != "Balcão") {
            let mut caixa = Caixa3::VAZIA;
            for o in cena
                .objetos
                .iter()
                .filter(|o| grupo_do_id[o.id as usize] == g.indice)
            {
                caixa = caixa.uniao(o.caixa);
            }
            assert!(
                (caixa.max[0] - caixa.min[0] - 300.0).abs() < 1e-6,
                "{}: {:?}",
                g.nome,
                caixa
            );
        }
    }

    /// Intervalo `(mín, máx)` de `u` e de `v` dos triângulos `[a, b]` da malha.
    fn faixa_uv(m: &MalhaMundo, tris: [usize; 2]) -> ([f32; 2], [f32; 2]) {
        let mut u = [f32::MAX, f32::MIN];
        let mut v = [f32::MAX, f32::MIN];
        for t in tris {
            for p in m.uvs[t] {
                u = [u[0].min(p[0]), u[1].max(p[0])];
                v = [v[0].min(p[1]), v[1].max(p[1])];
            }
        }
        (u, v)
    }

    #[test]
    fn o_veio_da_chapa_gira_os_uv_das_faces_e_das_bordas() {
        let uv_de = |veio| {
            let (p, _) = projeto_de_uma_chapa(veio, "MDF", None, false, None);
            CenaVista::montar(&p, &CenasImportadas::new())
                .objetos
                .remove(0)
                .malha
        };
        // Comprimento (e Indiferente, por convenção): U corre ao longo de X (800 mm), V em Y (500).
        for veio in [Veio::Comprimento, Veio::Indiferente] {
            let m = uv_de(veio);
            assert_eq!(m.uvs.len(), 12);
            let (u, v) = faixa_uv(&m, [2, 3]); // face de cima (z = 18)
            assert_eq!((u, v), ([0.0, 800.0], [0.0, 500.0]), "{veio:?}");
            // A borda y = 0 (C1) segue o veio: u ao longo de X, v na espessura.
            let (u, v) = faixa_uv(&m, [4, 5]);
            assert_eq!((u, v), ([0.0, 800.0], [0.0, 18.0]));
        }
        // Largura: U corre ao longo de Y (500 mm), V em X (800): o padrão gira 90 graus.
        let m = uv_de(Veio::Largura);
        let (u, v) = faixa_uv(&m, [2, 3]);
        assert_eq!((u, v), ([0.0, 500.0], [0.0, 800.0]));
        // Borda x = 0 (L1): o veio (Y) está no plano da face: u em Y.
        let (u, v) = faixa_uv(&m, [8, 9]);
        assert_eq!((u, v), ([0.0, 500.0], [0.0, 18.0]));
        // Borda y = 0 (C1): é a face de corte do veio (Y é a normal): u no eixo mais longo (X).
        let (u, v) = faixa_uv(&m, [4, 5]);
        assert_eq!((u, v), ([0.0, 800.0], [0.0, 18.0]));
    }

    #[test]
    fn o_uv_nao_depende_da_posicao_da_chapa() {
        // O UV é local à peça: girar e mover a chapa não muda o padrão sobre ela.
        let a = MalhaMundo::caixa_orientada_veio(
            &Transformacao::identidade(),
            800.0,
            500.0,
            18.0,
            [1; 4],
            EixoLocal::X,
        );
        let t = Transformacao::rotacao_z(90.0).com_translacao(1.0e6, -3.0e5, 700.0);
        let b = MalhaMundo::caixa_orientada_veio(&t, 800.0, 500.0, 18.0, [1; 4], EixoLocal::X);
        assert_eq!(a.uvs, b.uvs);
    }

    #[test]
    fn projecao_por_caixa_usa_o_eixo_dominante_da_normal() {
        let tri = [
            [100.0, 200.0, 5.0],
            [110.0, 200.0, 5.0],
            [100.0, 230.0, 5.0],
        ];
        let uv = projecao_por_caixa(tri, [0.0, 0.0, 1.0], [100.0, 200.0, 0.0]);
        assert_eq!(uv, [[0.0, 0.0], [10.0, 0.0], [0.0, 30.0]]);
        // Normal em Y: (x, z); em X: (y, z).
        let uv = projecao_por_caixa(tri, [0.0, 1.0, 0.0], [0.0; 3]);
        assert_eq!(uv[1], [110.0, 5.0]);
        let uv = projecao_por_caixa(tri, [1.0, 0.0, 0.0], [0.0; 3]);
        assert_eq!(uv[2], [230.0, 5.0]);
        // Malha sem UV usa a projeção na origem da caixa do objeto.
        let m = MalhaMundo::caixa_orientada(&Transformacao::identidade(), 10.0, 10.0, 10.0, [1; 4]);
        assert!(m.uvs.is_empty());
        assert_eq!(m.uv_do_triangulo(2, [0.0; 3]).len(), 3);
    }

    /// A chapa de [`projeto_de_uma_chapa`] (800 × 500 × 18, identidade) com os recortes retangulares
    /// `[x0, y0, x1, y1]` (mm, sistema da chapa) na face principal.
    fn projeto_com_recortes(recortes: &[[f64; 4]], fita: Option<&str>) -> Projeto {
        use modelo::{Medida, OrigemUsinagem, Ponto2, Usinagem};
        let (mut projeto, _) = projeto_de_uma_chapa(Veio::Comprimento, "MDF", None, false, fita);
        let id = projeto
            .chapas()
            .iter()
            .next()
            .map(|(id, _)| id)
            .expect("uma chapa");
        let mm = |v: f64| Medida::de_mm(v).expect("medida");
        let usinagens: Vec<Usinagem> = recortes
            .iter()
            .map(|&[x0, y0, x1, y1]| Usinagem::Recorte {
                contorno: vec![
                    Ponto2::novo(mm(x0), mm(y0)),
                    Ponto2::novo(mm(x1), mm(y0)),
                    Ponto2::novo(mm(x1), mm(y1)),
                    Ponto2::novo(mm(x0), mm(y1)),
                ],
                origem: OrigemUsinagem::Receita,
                fita: None,
            })
            .collect();
        projeto
            .transacao("recortes", |tx| {
                tx.alterar(id, move |c| c.usinagens = usinagens)?;
                Ok(())
            })
            .expect("recortes");
        projeto
    }

    /// Nenhum vértice da malha está **dentro** (estritamente) de um dos recortes.
    fn sem_vertice_dentro(m: &MalhaMundo, recortes: &[[f64; 4]]) -> bool {
        m.posicoes.iter().all(|p| {
            recortes
                .iter()
                .all(|&[x0, y0, x1, y1]| !(x0 < p[0] && p[0] < x1 && y0 < p[1] && p[1] < y1))
        })
    }

    /// Uma aresta com as duas pontas no mesmo par de vértices, em qualquer ordem.
    fn chaves_das_arestas(arestas: &[[u32; 2]]) -> Vec<[u32; 2]> {
        let mut r: Vec<[u32; 2]> = arestas
            .iter()
            .map(|a| [a[0].min(a[1]), a[0].max(a[1])])
            .collect();
        r.sort_unstable();
        r
    }

    #[test]
    fn caixa_de_partes_com_uma_parte_inteira_e_a_caixa_de_sempre() {
        let t = Transformacao::rotacao_z(30.0).com_translacao(1000.0, -500.0, 200.0);
        let inteira =
            MalhaMundo::caixa_orientada_veio(&t, 800.0, 500.0, 18.0, [1; 4], EixoLocal::Y);
        let partes = MalhaMundo::caixa_de_partes_veio(
            &t,
            800.0,
            500.0,
            18.0,
            &[[0.0, 800.0, 0.0, 500.0]],
            [1; 4],
            EixoLocal::Y,
        );
        assert_eq!(partes.posicoes, inteira.posicoes);
        assert_eq!(partes.triangulos, inteira.triangulos);
        assert_eq!(partes.uvs, inteira.uvs);
        assert_eq!(partes.cores, inteira.cores);
        assert_eq!(
            chaves_das_arestas(&partes.arestas),
            chaves_das_arestas(&inteira.arestas)
        );
    }

    #[test]
    fn prateleira_de_canto_tem_uma_caixa_por_parte_sem_vertice_no_recorte() {
        let recorte = [600.0, 300.0, 800.0, 500.0];
        let projeto = projeto_com_recortes(&[recorte], None);
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        // Um objeto só. Duas partes dão 4 triângulos de cima e de baixo cada (8); o contorno tem 6
        // lados inteiros, 2 triângulos cada (12): 20. Nenhuma face interna.
        assert_eq!(cena.objetos.len(), 1);
        let m = &cena.objetos[0].malha;
        assert_eq!(m.triangulos.len(), 20);
        assert!(sem_vertice_dentro(m, &[recorte]));
        assert!(centros_fora_dos_recortes(m, &[recorte]));
        assert!(todo_vertice_usado(m));
        // O L tem 6 lados inteiros: 6 em cima, 6 em baixo e 6 verticais (uma por quina) = 18. A
        // junção das duas partes (y = 300, de x = 0 a 600) não é aresta.
        assert_eq!(m.arestas.len(), 18);
        // Um trecho horizontal (x diferente nas pontas) sobre y = 300 com x até 600 é a junção.
        let junta = m.arestas.iter().any(|a| {
            let (p, q) = (m.posicoes[a[0] as usize], m.posicoes[a[1] as usize]);
            (p[1] - 300.0).abs() < 1e-9
                && (q[1] - 300.0).abs() < 1e-9
                && (p[0] - q[0]).abs() > 1e-9
                && p[0].max(q[0]) <= 600.0 + 1e-9
        });
        assert!(!junta, "a junção entre as partes não é aresta");
        // A caixa inteira da chapa não muda: as dimensões são as da chapa (800 × 500 × 18).
        assert_eq!(cena.objetos[0].dimensoes_mm, Some([800.0, 500.0, 18.0]));
    }

    #[test]
    fn dois_recortes_dao_as_partes_de_partes_retangulares_e_nenhum_vertice_dentro() {
        let recortes = [[600.0, 300.0, 800.0, 500.0], [0.0, 0.0, 100.0, 100.0]];
        let projeto = projeto_com_recortes(&recortes, None);
        let chapa = projeto
            .chapas()
            .iter()
            .next()
            .map(|(_, c)| c.clone())
            .expect("chapa");
        let partes = chapa.partes_retangulares();
        // As partes cobrem a chapa menos os recortes: 800 × 500 − 200 × 200 − 100 × 100.
        let area: f64 = partes
            .iter()
            .map(|p| (p[1].mm() - p[0].mm()) * (p[3].mm() - p[2].mm()))
            .sum();
        assert_eq!(area, 800.0 * 500.0 - 200.0 * 200.0 - 100.0 * 100.0);
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        assert_eq!(cena.objetos.len(), 1);
        let m = &cena.objetos[0].malha;
        // Dois recortes (um de canto e um no canto oposto) deixam 3 partes: 700 × 100, 800 × 200 e
        // 600 × 200 mm. Cada parte, 4 triângulos de cima e de baixo (12); o contorno tem 8 lados
        // inteiros, 2 triângulos cada (16): 28. O contorno tem 8 lados, então 8 em cima, 8 em
        // baixo e 8 verticais: 24 arestas.
        assert_eq!(partes.len(), 3);
        assert_eq!(m.triangulos.len(), 28);
        assert_eq!(m.arestas.len(), 24);
        assert!(todo_vertice_usado(m));
        assert!(sem_vertice_dentro(m, &recortes));
        assert!(centros_fora_dos_recortes(m, &recortes));
    }

    /// O centro de cada triângulo da malha está fora (estritamente) de todo recorte: a malha não
    /// cobre um recorte, nem por uma face nem por uma caixa.
    fn centros_fora_dos_recortes(m: &MalhaMundo, recortes: &[[f64; 4]]) -> bool {
        (0..m.triangulos.len()).all(|i| {
            let v = m.vertices_do_triangulo(i);
            let centro = [0, 1, 2].map(|k| (v[0][k] + v[1][k] + v[2][k]) / 3.0);
            recortes.iter().all(|&[x0, y0, x1, y1]| {
                !(x0 < centro[0] && centro[0] < x1 && y0 < centro[1] && centro[1] < y1)
            })
        })
    }

    /// Os recortes do L (um canto cortado) e do L de dois recortes (cantos opostos), e as partes de
    /// cada um (`[x0, x1, y0, y1]` em mm, a região da chapa menos os recortes).
    const L_UM_RECORTE: [[f64; 4]; 1] = [[600.0, 300.0, 800.0, 500.0]];
    const L_DOIS_RECORTES: [[f64; 4]; 2] = [[600.0, 300.0, 800.0, 500.0], [0.0, 0.0, 100.0, 100.0]];
    const PARTES_DO_L: [[f64; 4]; 2] = [[0.0, 800.0, 0.0, 300.0], [0.0, 600.0, 300.0, 500.0]];
    const PARTES_DO_L_DOIS: [[f64; 4]; 3] = [
        [100.0, 800.0, 0.0, 100.0],
        [0.0, 800.0, 100.0, 300.0],
        [0.0, 600.0, 300.0, 500.0],
    ];

    /// A malha da chapa de [`projeto_com_recortes`] com os recortes dados (sem fita).
    fn malha_com_recortes(recortes: &[[f64; 4]]) -> MalhaMundo {
        let projeto = projeto_com_recortes(recortes, None);
        let mut cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        cena.objetos.remove(0).malha
    }

    /// Todo vértice de `posicoes` é usado por algum triângulo.
    fn todo_vertice_usado(m: &MalhaMundo) -> bool {
        let mut usado = vec![false; m.posicoes.len()];
        for tri in &m.triangulos {
            for &i in tri {
                usado[i as usize] = true;
            }
        }
        usado.iter().all(|&u| u)
    }

    /// Interseção da reta `origem + t·dir`, com `t > 0`, com o triângulo `tri` (Möller–Trumbore).
    fn reta_acerta(tri: [V3; 3], origem: V3, dir: V3) -> bool {
        let (e1, e2) = (subtrair(tri[1], tri[0]), subtrair(tri[2], tri[0]));
        let p = cruz(dir, e2);
        let det = dot(e1, p);
        if det.abs() < 1e-12 {
            return false;
        }
        let s = subtrair(origem, tri[0]);
        let u = dot(s, p) / det;
        let q = cruz(s, e1);
        let v = dot(dir, q) / det;
        let t = dot(e2, q) / det;
        (0.0..=1.0).contains(&u) && v >= 0.0 && u + v <= 1.0 && t > 1e-9
    }

    /// `p` está dentro (estritamente) de alguma parte, entre z = 0 e z = `e`.
    fn dentro_da_chapa(p: V3, partes: &[[f64; 4]], e: f64) -> bool {
        partes.iter().any(|&[x0, x1, y0, y1]| {
            x0 < p[0] && p[0] < x1 && y0 < p[1] && p[1] < y1 && 0.0 < p[2] && p[2] < e
        })
    }

    #[test]
    fn nenhuma_face_interna_na_juncao_das_partes() {
        // De um ponto dentro da chapa, cada reta sai por uma face só. Uma face interna na junção
        // das partes (y = 300 no L) daria uma saída a mais para as retas que a cruzam.
        let pontos = [
            [301.3, 297.7, 9.1],
            [301.3, 250.2, 9.1],
            [100.4, 400.6, 4.3],
            [650.2, 150.7, 13.9],
        ];
        let direcoes = [
            [1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
        ];
        for recortes in [&L_UM_RECORTE[..], &L_DOIS_RECORTES[..]] {
            let m = malha_com_recortes(recortes);
            for p in pontos {
                for d in direcoes {
                    let saidas = (0..m.triangulos.len())
                        .filter(|&i| reta_acerta(m.vertices_do_triangulo(i), p, d))
                        .count();
                    assert_eq!(saidas, 1, "reta de {p:?} na direção {d:?}");
                }
            }
        }
    }

    #[test]
    fn faces_apontam_para_fora_e_o_volume_e_a_area_das_partes() {
        const E: f64 = 18.0;
        for (recortes, partes) in [
            (&L_UM_RECORTE[..], &PARTES_DO_L[..]),
            (&L_DOIS_RECORTES[..], &PARTES_DO_L_DOIS[..]),
        ] {
            let m = malha_com_recortes(recortes);
            // Com os triângulos virados para fora, o volume com sinal é a área das partes × e.
            let area: f64 = partes
                .iter()
                .map(|&[x0, x1, y0, y1]| (x1 - x0) * (y1 - y0))
                .sum();
            let volume: f64 = (0..m.triangulos.len())
                .map(|i| {
                    let [a, b, c] = m.vertices_do_triangulo(i);
                    dot(a, cruz(b, c)) / 6.0
                })
                .sum();
            assert!(
                (volume - area * E).abs() < 1e-6 * area * E,
                "volume {volume}"
            );
            // Logo à frente de cada face, na normal, já não há matéria da chapa.
            for i in 0..m.triangulos.len() {
                let v = m.vertices_do_triangulo(i);
                let centro = [0, 1, 2].map(|k| (v[0][k] + v[1][k] + v[2][k]) / 3.0);
                let n = m.normal_do_triangulo(i);
                let logo_a_frente = [0, 1, 2].map(|k| centro[k] + 1e-3 * n[k]);
                assert!(
                    !dentro_da_chapa(logo_a_frente, partes, E),
                    "triângulo {i} aponta para dentro"
                );
            }
        }
    }

    #[test]
    fn todo_vertice_e_usado_por_algum_triangulo() {
        // Antes, as arestas partidas no contorno criavam vértices que nenhum triângulo usava.
        for recortes in [&L_UM_RECORTE[..], &L_DOIS_RECORTES[..]] {
            let m = malha_com_recortes(recortes);
            assert!(todo_vertice_usado(&m));
        }
    }

    #[test]
    fn chapa_sem_recorte_e_a_malha_de_antes() {
        // Sem recorte, `montar` não passa pela malha por partes: a malha do objeto é, ponto por
        // ponto, a de `caixa_orientada_veio` com a transformação do móvel levada à chapa.
        let projeto = projeto_de_uma_chapa(Veio::Comprimento, "MDF", None, false, None).0;
        let chapa = projeto
            .chapas()
            .iter()
            .next()
            .map(|(_, c)| c.clone())
            .expect("chapa");
        let movel = projeto.obter(chapa.movel).expect("móvel");
        let t = movel.posicao.compor(&chapa.posicao);
        let antiga = MalhaMundo::caixa_orientada_veio(
            &t,
            chapa.comprimento.mm(),
            chapa.largura.mm(),
            chapa.espessura.mm(),
            cor_na_cena(
                projeto.obter(chapa.material),
                &ImagensDoCatalogo::new(),
                &mut ChavesDasTexturas::new(),
            ),
            EixoLocal::do_veio(chapa.veio),
        );
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        assert_eq!(cena.objetos.len(), 1);
        let m = &cena.objetos[0].malha;
        assert_eq!(m.posicoes, antiga.posicoes);
        assert_eq!(m.triangulos, antiga.triangulos);
        assert_eq!(m.uvs, antiga.uvs);
        assert_eq!(m.cores, antiga.cores);
        assert_eq!(m.arestas, antiga.arestas);
        assert_eq!(m.triangulos.len(), 12);
    }

    #[test]
    fn fita_so_nas_faces_que_estao_sobre_a_borda_da_chapa() {
        let recorte = [600.0, 300.0, 800.0, 500.0];
        let projeto = projeto_com_recortes(&[recorte], Some("Fita preta"));
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let m = &cena.objetos[0].malha;
        assert_eq!(cena.aparencias[1].nome, "Fita preta");
        // Triângulo cujos três vértices estão numa mesma borda da chapa (x = 0, x = 800, y = 0 ou
        // y = 500): a face está sobre a borda. Uma face de corte ou a junção não estão.
        let sobre_a_borda = |i: usize| {
            let v = m.vertices_do_triangulo(i);
            [(0, 0.0), (0, 800.0), (1, 0.0), (1, 500.0)]
                .iter()
                .any(|&(eixo, valor)| v.iter().all(|p| (p[eixo] - valor).abs() < 1e-9))
        };
        let com_fita: Vec<usize> = (0..m.triangulos.len())
            .filter(|&i| m.aparencia_do_triangulo(i) == 2)
            .collect();
        let na_borda: Vec<usize> = (0..m.triangulos.len())
            .filter(|&i| sobre_a_borda(i))
            .collect();
        // O contorno do L tem quatro lados sobre a borda da chapa: C1 (y = 0), L2 (x = 800), C2
        // (y = 500) e L1 (x = 0), com 2 triângulos cada (8). O corte e a junção ficam com o MDF.
        assert_eq!(na_borda.len(), 8);
        assert_eq!(com_fita, na_borda);
    }

    #[test]
    fn o_veio_continua_pelas_partes_no_uv_da_face_de_cima() {
        let recorte = [600.0, 300.0, 800.0, 500.0];
        let projeto = projeto_com_recortes(&[recorte], None);
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let m = &cena.objetos[0].malha;
        // Veio ao longo do comprimento: na face de cima (z = 18) o UV é (x, y) da chapa, também na
        // parte de cima (x de 0 a 600, y de 300 a 500) e na de baixo.
        let mut conferidos = 0;
        for i in 0..m.triangulos.len() {
            let v = m.vertices_do_triangulo(i);
            if v.iter().all(|p| (p[2] - 18.0).abs() < 1e-9) {
                for (j, p) in v.iter().enumerate() {
                    let uv = m.uvs[i][j];
                    assert!(
                        (uv[0] - p[0] as f32).abs() < 1e-3 && (uv[1] - p[1] as f32).abs() < 1e-3
                    );
                    conferidos += 1;
                }
            }
        }
        assert_eq!(conferidos, 12);
    }

    #[test]
    fn material_com_padrao_gerado_ganha_textura_e_precedencia_da_foto() {
        use modelo::AparenciaMaterial;
        let padrao = PadraoMaterial::Concreto {
            cor: [100; 3],
            semente: 4,
        };
        let ap = AparenciaMaterial {
            padrao: Some(padrao.clone()),
            tamanho_mm: Some([500.0, 400.0]),
            rugosidade: Some(0.2),
            metalico: Some(0.5),
            ..AparenciaMaterial::default()
        };
        let (p, recurso) =
            projeto_de_uma_chapa(Veio::Comprimento, "MDF", Some(ap.clone()), false, None);
        let cena = CenaVista::montar(&p, &CenasImportadas::new());
        let a = &cena.aparencias[0];
        assert_eq!(a.textura_cor, Some(0));
        assert_eq!((a.rugosidade, a.metalico), (0.2, 0.5));
        assert_eq!(cena.texturas.len(), 1);
        assert_eq!(cena.texturas[0].tamanho_mm, [500.0, 400.0]);
        assert_eq!(cena.texturas[0].fonte, FonteTextura::Gerada(padrao));
        // Com a foto do catálogo entre as imagens, ela vale mais que o padrão e cobre a chapa
        // inteira (2750 x 1850 mm) quando o tamanho não foi dado.
        let (p, recurso2) = projeto_de_uma_chapa(
            Veio::Comprimento,
            "MDF",
            Some(AparenciaMaterial {
                tamanho_mm: None,
                ..ap
            }),
            true,
            None,
        );
        let _ = recurso;
        let mut imagens = ImagensDoCatalogo::new();
        imagens.insert(recurso2, Arc::from(vec![1u8, 2, 3]));
        let cena = CenaVista::montar_com_imagens(&p, &CenasImportadas::new(), &imagens);
        assert!(matches!(cena.texturas[0].fonte, FonteTextura::Imagem(_)));
        assert_eq!(cena.texturas[0].tamanho_mm, [2750.0, 1850.0]);
        // Sem os bytes da foto (recurso fora de `imagens`), cai no padrão gerado.
        let cena = CenaVista::montar(&p, &CenasImportadas::new());
        assert!(matches!(cena.texturas[0].fonte, FonteTextura::Gerada(_)));
    }

    #[test]
    fn a_foto_do_material_leva_o_relevo_e_a_rugosidade_do_catalogo() {
        use modelo::{AparenciaMaterial, MapasMaterial};
        // `mapas_da_foto` é a parte que lê os mapas: os ids são os do material (o projeto que os
        // cita é o do app; aqui basta a tabela de bytes).
        let relevo = Id::novo();
        let rugosidade = Id::novo();
        let ap = AparenciaMaterial {
            rugosidade: Some(0.4),
            mapas: Some(MapasMaterial {
                relevo: Some(relevo),
                rugosidade: Some(rugosidade),
            }),
            ..AparenciaMaterial::default()
        };
        let mut imagens = ImagensDoCatalogo::new();
        imagens.insert(relevo, Arc::from(b"relevo".to_vec()));
        imagens.insert(rugosidade, Arc::from(b"rugosidade".to_vec()));
        let mapas = mapas_da_foto(Some(&ap), &imagens, &mut ChavesDasTexturas::new());
        let r = mapas.relevo.as_ref().expect("relevo");
        assert_eq!(&*r.bytes, b"relevo");
        let m = mapas.rugosidade.as_ref().expect("rugosidade");
        assert_eq!(&*m.imagem.bytes, b"rugosidade");
        // A rugosidade da aparência (0,4 aqui) não vai para a foto: o mapa é a rugosidade dela.
        // Mapa sem os bytes no catálogo fica de fora; o outro segue.
        imagens.remove(&relevo);
        let mapas = mapas_da_foto(Some(&ap), &imagens, &mut ChavesDasTexturas::new());
        assert!(mapas.relevo.is_none());
        assert!(mapas.rugosidade.is_some());
        // Sem mapas, nada.
        assert!(mapas_da_foto(None, &imagens, &mut ChavesDasTexturas::new()).e_vazio());
        assert!(
            mapas_da_foto(
                Some(&AparenciaMaterial::default()),
                &imagens,
                &mut ChavesDasTexturas::new()
            )
            .e_vazio()
        );
    }

    #[test]
    fn a_regra_pelo_nome_da_madeira_pedra_e_metal_e_o_mdf_branco_fica_liso() {
        let montar = |nome: &str| {
            let (p, _) = projeto_de_uma_chapa(Veio::Comprimento, nome, None, false, None);
            CenaVista::montar(&p, &CenasImportadas::new())
        };
        let c = montar("MDF Carvalho Hanover");
        assert_eq!(c.aparencias[0].textura_cor, Some(0));
        let FonteTextura::Gerada(PadraoMaterial::Madeira {
            cor_clara,
            cor_escura,
            ..
        }) = &c.texturas[0].fonte
        else {
            panic!("{:?}", c.texturas);
        };
        // A cor do material (200, 160, 110) fica entre a clara e a escura.
        assert!(cor_clara[0] > 200 && cor_escura[0] < 200);
        assert!(matches!(
            montar("Granito Preto São Gabriel").texturas[0].fonte,
            FonteTextura::Gerada(PadraoMaterial::Pedra { .. })
        ));
        assert!(matches!(
            montar("Porcelanato 60x60").texturas[0].fonte,
            FonteTextura::Gerada(PadraoMaterial::Azulejo { .. })
        ));
        let inox = montar("Inox escovado");
        assert!(matches!(
            inox.texturas[0].fonte,
            FonteTextura::Gerada(PadraoMaterial::MetalEscovado { .. })
        ));
        assert_eq!(inox.aparencias[0].metalico, 1.0);
        // Sem palavra-chave: liso, só a cor.
        let c = montar("MDF Branco TX");
        assert!(c.texturas.is_empty() && c.aparencias[0].textura_cor.is_none());
    }

    #[test]
    fn as_bordas_com_fita_levam_a_aparencia_da_fita() {
        let (p, _) =
            projeto_de_uma_chapa(Veio::Comprimento, "MDF", None, false, Some("Fita preta"));
        let c = CenaVista::montar(&p, &CenasImportadas::new());
        assert_eq!(c.aparencias.len(), 2);
        assert_eq!(c.aparencias[1].nome, "Fita preta");
        // A COR é a da fita ([20, 30, 40]) e não a da chapa ([200, 160, 110]).
        assert_eq!(c.aparencias[0].cor_base[..3], [200, 160, 110]);
        assert_eq!(c.aparencias[1].cor_base[..3], [20, 30, 40]);
        let m = &c.objetos[0].malha;
        // As faces largas ficam com o MDF (1); as 4 bordas (triângulos 4 a 11) com a fita (2).
        assert_eq!(m.aparencias, vec![1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2]);
        // Sem fita, tudo é o MDF.
        let (p, _) = projeto_de_uma_chapa(Veio::Comprimento, "MDF", None, false, None);
        let c = CenaVista::montar(&p, &CenasImportadas::new());
        assert_eq!(c.objetos[0].malha.aparencias, vec![1; 12]);
    }

    #[test]
    fn a_fita_de_madeira_gera_o_padrao_com_a_cor_da_fita_e_nao_da_chapa() {
        // Fita "Carvalho" escura numa chapa clara: a madeira gerada parte da cor da fita.
        let (p, _) =
            projeto_de_uma_chapa(Veio::Comprimento, "MDF", None, false, Some("Fita Carvalho"));
        let c = CenaVista::montar(&p, &CenasImportadas::new());
        let ft = c.aparencias[1].textura_cor.expect("a fita tem textura");
        let FonteTextura::Gerada(PadraoMaterial::Madeira {
            cor_clara,
            cor_escura,
            ..
        }) = &c.texturas[ft as usize].fonte
        else {
            panic!("esperava madeira gerada");
        };
        // [20, 30, 40] x 1,18 e x 0,72 (e não [200, 160, 110] x 1,18 / x 0,72).
        assert_eq!(*cor_clara, [24, 35, 47]);
        assert_eq!(*cor_escura, [14, 22, 29]);
    }

    /// Uma cena de três caixas (ids 1 a 3), a segunda e a terceira de grupos diferentes.
    fn cena_de_tres_caixas() -> CenaVista {
        let mut c = CenaVista::vazia();
        for (i, grupo) in ["A", "B", "C"].into_iter().enumerate() {
            let t = Transformacao::translacao(100.0 * i as f64, 0.0, 0.0);
            let id = c.adicionar(
                ReferenciaObjeto::Decoracao {
                    malha: Id::de_uuid(modelo::Uuid::from_u128(i as u128 + 1)),
                },
                format!("caixa {i}"),
                MalhaMundo::caixa_orientada(&t, 10.0, 10.0, 10.0, [1, 2, 3, 255]),
            );
            c.definir_papel(
                id,
                PapelIa {
                    grupo: grupo.into(),
                    tipo: TipoIa::Chapa,
                },
            );
        }
        c.dimensoes_dos_grupos.insert("A".into(), [1.0, 2.0, 3.0]);
        c.dimensoes_dos_grupos.insert("C".into(), [4.0, 5.0, 6.0]);
        c
    }

    #[test]
    fn sem_decoracoes_e_sem_objetos_ids_renumeram_os_ids_e_a_lista_de_grupos_nao_quebra() {
        // Sem o suspeito (ou sem os pontos técnicos) a cena fica com ids 1..n. A lista de grupos
        // (`grupos_da_cena`) indexa pelo id: com os ids antigos (1 e 3, sem o 2) dava pânico.
        let c = cena_de_tres_caixas();
        let excl: BTreeSet<Id<ObjetoMalha>> =
            BTreeSet::from([Id::de_uuid(modelo::Uuid::from_u128(2))]);
        let sem_deco = c.sem_decoracoes(&excl);
        assert_eq!(
            sem_deco.objetos.iter().map(|o| o.id).collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert_eq!(sem_deco.objeto(2).unwrap().nome, "caixa 2");
        let grupos = crate::maquete::grupos_da_cena(&sem_deco);
        assert_eq!(grupos.len(), sem_deco.objetos.len() + 1);
        assert!(grupos[1] != 0 && grupos[2] != 0);

        let sem_id = c.sem_objetos_ids(&BTreeSet::from([2u32]));
        assert_eq!(
            sem_id.objetos.iter().map(|o| o.id).collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert_eq!(sem_id.objeto(2).unwrap().nome, "caixa 2");
        let grupos = crate::maquete::grupos_da_cena(&sem_id);
        assert_eq!(grupos.len(), sem_id.objetos.len() + 1);
    }

    #[test]
    fn filtrada_renumera_os_ids_e_so_guarda_os_grupos_que_ficam() {
        let c = cena_de_tres_caixas();
        let f = c.filtrada(|o| o.id != 2);
        assert_eq!(f.objetos.len(), 2);
        assert_eq!(
            f.objetos.iter().map(|o| o.id).collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert_eq!(f.objetos[1].nome, "caixa 2");
        assert_eq!(f.objeto(2).unwrap().nome, "caixa 2");
        assert_eq!(f.caixa().max[0], 210.0);
        assert!(f.dimensoes_dos_grupos.contains_key("A"));
        assert!(f.dimensoes_dos_grupos.contains_key("C"));
        // A original não muda.
        assert_eq!(c.objetos.len(), 3);
        assert!(c.filtrada(|_| false).objetos.is_empty());
    }

    #[test]
    fn transformada_leva_as_malhas_e_refaz_as_caixas() {
        let c = cena_de_tres_caixas();
        let t = Transformacao::translacao(5.0, -20.0, 7.0);
        let n = c.transformada(&t);
        assert_eq!(n.objetos[0].caixa.min, [5.0, -20.0, 7.0]);
        assert_eq!(n.objetos[2].caixa.max, [215.0, -10.0, 17.0]);
        // Ida e volta pela inversa devolve a cena.
        let volta = n.transformada(&t.inversa());
        for (a, b) in volta.objetos.iter().zip(&c.objetos) {
            for (p, q) in a.malha.posicoes.iter().zip(&b.malha.posicoes) {
                for k in 0..3 {
                    assert!((p[k] - q[k]).abs() < 1e-9);
                }
            }
        }
    }

    #[test]
    fn deslocar_objetos_so_move_os_pedidos() {
        let mut c = cena_de_tres_caixas();
        c.deslocar_objetos(&[2, 99], [0.0, -30.0, 0.0]);
        assert_eq!(c.objetos[0].caixa.min[1], 0.0);
        assert_eq!(c.objetos[1].caixa.min[1], -30.0);
        assert_eq!(c.objetos[1].caixa.max[1], -20.0);
        assert_eq!(c.objetos[1].malha.posicoes[0][1], -30.0);
        assert_eq!(c.objetos[2].caixa.min[1], 0.0);
    }

    #[test]
    fn cor_de_nome_e_estavel() {
        assert_eq!(cor_de_nome("MDF Branco"), cor_de_nome("MDF Branco"));
        assert_eq!(cor_de_nome(""), COR_PADRAO_CHAPA);
    }

    /// Uma chapa `c × l` com os recortes dados (contorno em mm, e se o recorte leva fita). A fita
    /// vai só nas arestas dos recortes; as bordas da chapa ficam sem fita, salvo se `bordas_com_fita`.
    fn projeto_com_chanfros(
        c: f64,
        l: f64,
        recortes: &[(Vec<(f64, f64)>, bool)],
        bordas_com_fita: bool,
    ) -> Projeto {
        use modelo::{Fitas, Medida, OrigemUsinagem, Ponto2, Usinagem};
        let (mut projeto, _) =
            projeto_de_uma_chapa(Veio::Comprimento, "MDF", None, false, Some("Fita preta"));
        let id_chapa = projeto
            .chapas()
            .iter()
            .next()
            .map(|(id, _)| id)
            .expect("uma chapa");
        let fita = projeto
            .materiais()
            .iter()
            .find(|(_, m)| matches!(m.tipo, TipoMaterial::Fita { .. }))
            .map(|(id, _)| id)
            .expect("uma fita");
        let mm = |v: f64| Medida::de_mm(v).expect("medida");
        let usinagens: Vec<Usinagem> = recortes
            .iter()
            .map(|(contorno, com_fita)| Usinagem::Recorte {
                contorno: contorno
                    .iter()
                    .map(|&(x, y)| Ponto2::novo(mm(x), mm(y)))
                    .collect(),
                origem: OrigemUsinagem::Receita,
                fita: com_fita.then_some(fita),
            })
            .collect();
        let fitas = if bordas_com_fita {
            Fitas::todas(Some(fita))
        } else {
            Fitas::default()
        };
        projeto
            .transacao("chanfros", move |tx| {
                tx.alterar(id_chapa, move |ch| {
                    ch.comprimento = mm(c);
                    ch.largura = mm(l);
                    ch.fitas = fitas;
                    ch.usinagens = usinagens;
                })
            })
            .expect("chanfros");
        projeto
    }

    /// O contorno do trapézio da base de B: o triângulo de canto (0,0), (322,0), (322,322) tirado de
    /// uma chapa de 322 × 900. A hipotenusa vai de (0,0) a (322,322).
    fn trapezio() -> Projeto {
        projeto_com_chanfros(
            322.0,
            900.0,
            &[(vec![(0.0, 0.0), (322.0, 0.0), (322.0, 322.0)], true)],
            false,
        )
    }

    /// Dá a aparência de nome `nome` (o índice na tabela da cena).
    fn aparencia_com_nome(cena: &CenaVista, nome: &str) -> IdAparencia {
        (1..=cena.aparencias.len() as IdAparencia)
            .find(|&i| cena.aparencia(i).is_some_and(|a| a.nome == nome))
            .expect("aparência da fita")
    }

    /// Malha fechada: cada aresta de triângulo (pelos índices dos vértices) é de exatamente dois
    /// triângulos. Uma face que falta, ou uma sobrando, quebra isso.
    fn fechada(m: &MalhaMundo) -> bool {
        let mut contagem: HashMap<(u32, u32), u32> = HashMap::new();
        for t in &m.triangulos {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                *contagem.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        contagem.values().all(|&n| n == 2)
    }

    /// Triângulos de face lateral (normal sem componente em z).
    fn laterais(m: &MalhaMundo) -> Vec<usize> {
        (0..m.triangulos.len())
            .filter(|&i| m.normal_do_triangulo(i)[2].abs() < 1e-9)
            .collect()
    }

    #[test]
    fn trapezio_tem_doze_triangulos_e_so_faces_do_contorno() {
        let cena = CenaVista::montar(&trapezio(), &CenasImportadas::new());
        assert_eq!(cena.objetos.len(), 1);
        let m = &cena.objetos[0].malha;
        // Quatro lados de contorno (a hipotenusa e três bordas), 2 triângulos cada (8); a parte, em
        // cima e embaixo, em leque de 2 triângulos cada (4). Doze, como um retângulo.
        assert_eq!(m.triangulos.len(), 12);
        assert_eq!(laterais(m).len(), 8);
        assert!(fechada(m));
        // Nenhuma face lateral passa por dentro do trapézio: cada uma está sobre o contorno, que é
        // x = 0, x = 322, y = 900 ou a hipotenusa y = x.
        let sobre_o_contorno = |p: V3| {
            p[0].abs() < 1e-9
                || (p[0] - 322.0).abs() < 1e-9
                || (p[1] - 900.0).abs() < 1e-9
                || (p[0] - p[1]).abs() < 1e-9
        };
        for i in laterais(m) {
            let v = m.vertices_do_triangulo(i);
            assert!(
                v.iter().all(|p| sobre_o_contorno(*p)),
                "lateral fora do contorno: {v:?}"
            );
        }
        assert!(todo_vertice_usado(m));
    }

    #[test]
    fn normal_da_face_inclinada_do_trapezio_e_um_sobre_raiz_de_dois() {
        let cena = CenaVista::montar(&trapezio(), &CenasImportadas::new());
        let m = &cena.objetos[0].malha;
        let inclinadas: Vec<usize> = laterais(m)
            .into_iter()
            .filter(|&i| {
                m.vertices_do_triangulo(i)
                    .iter()
                    .all(|p| (p[0] - p[1]).abs() < 1e-9)
            })
            .collect();
        // A hipotenusa tem dois triângulos, e a normal aponta para fora da matéria: (1, −1)/√2.
        assert_eq!(inclinadas.len(), 2);
        let raiz = std::f64::consts::FRAC_1_SQRT_2;
        for i in inclinadas {
            let n = m.normal_do_triangulo(i);
            assert!(
                (n[0] - raiz).abs() < 1e-9 && (n[1] + raiz).abs() < 1e-9,
                "{n:?}"
            );
        }
    }

    #[test]
    fn face_inclinada_do_trapezio_leva_a_aparencia_da_fita() {
        let cena = CenaVista::montar(&trapezio(), &CenasImportadas::new());
        let m = &cena.objetos[0].malha;
        let fita = aparencia_com_nome(&cena, "Fita preta");
        // A fita do recorte: só os dois triângulos da hipotenusa, e nenhuma outra face lateral.
        let com_fita: Vec<usize> = laterais(m)
            .into_iter()
            .filter(|&i| m.aparencia_do_triangulo(i) == fita)
            .collect();
        assert_eq!(com_fita.len(), 2);
        assert!(com_fita.iter().all(|&i| {
            m.vertices_do_triangulo(i)
                .iter()
                .all(|p| (p[0] - p[1]).abs() < 1e-9)
        }));
    }

    #[test]
    fn prateleira_de_canto_com_chanfro_soma_as_areas_e_nao_tem_face_interna() {
        // Retângulo de fora (canto de 100 × 150, sem fita) e chanfro de 200 × 200 no canto oposto:
        // 240 000 − 15 000 − 20 000 = 205 000 mm² em duas partes, com a junção desencontrada.
        let retangulo = vec![(0.0, 0.0), (100.0, 0.0), (100.0, 150.0), (0.0, 150.0)];
        let chanfro = vec![(600.0, 0.0), (600.0, 200.0), (400.0, 0.0)];
        let projeto =
            projeto_com_chanfros(600.0, 400.0, &[(retangulo, false), (chanfro, true)], false);
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let m = &cena.objetos[0].malha;
        // Área da face de cima (normal +z): a área da peça.
        let area: f64 = (0..m.triangulos.len())
            .filter(|&i| m.normal_do_triangulo(i)[2] > 0.5)
            .map(|i| {
                let v = m.vertices_do_triangulo(i);
                let (u, w) = (
                    [v[1][0] - v[0][0], v[1][1] - v[0][1]],
                    [v[2][0] - v[0][0], v[2][1] - v[0][1]],
                );
                (u[0] * w[1] - u[1] * w[0]).abs() / 2.0
            })
            .sum();
        assert!((area - 205_000.0).abs() < 1e-3, "área {area}");
        // Nenhuma face lateral com o centro dentro de uma parte (uma face interna cairia ali).
        let partes = projeto
            .chapas()
            .iter()
            .next()
            .map(|(_, ch)| ch.partes_poligonais())
            .expect("chapa");
        for i in laterais(m) {
            let v = m.vertices_do_triangulo(i);
            let centro = [0, 1].map(|k| (v[0][k] + v[1][k] + v[2][k]) / 3.0);
            for parte in &partes {
                let q: Vec<[f64; 2]> = parte.iter().map(|p| [p.x.mm(), p.y.mm()]).collect();
                let dentro = (0..q.len()).all(|k| {
                    let (a, b) = (q[k], q[(k + 1) % q.len()]);
                    (b[0] - a[0]) * (centro[1] - a[1]) - (b[1] - a[1]) * (centro[0] - a[0]) > 1e-6
                });
                assert!(!dentro, "face lateral dentro da parte: {v:?}");
            }
        }
        assert!(todo_vertice_usado(m));
        // A junção desencontrada (a parte de cima termina em x = 550 e a de baixo vai até 600): o
        // trecho de 550 a 600 de y = 150 é contorno, e a malha fecha sem falta nem sobra de face.
        assert!(fechada(m));
    }

    #[test]
    fn borda_com_fita_so_no_trecho_que_sobra_do_contorno() {
        // Todas as bordas com fita e o chanfro com fita: o lado C1 (y = 0) foi tomado pelo triângulo,
        // então sobram as bordas L1, C2 e L2 e a hipotenusa. Quatro lados, cada um com fita.
        let projeto = projeto_com_chanfros(
            322.0,
            900.0,
            &[(vec![(0.0, 0.0), (322.0, 0.0), (322.0, 322.0)], true)],
            true,
        );
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let m = &cena.objetos[0].malha;
        let fita = aparencia_com_nome(&cena, "Fita preta");
        let com_fita: Vec<usize> = laterais(m)
            .into_iter()
            .filter(|&i| m.aparencia_do_triangulo(i) == fita)
            .collect();
        assert_eq!(com_fita.len(), 8, "{com_fita:?}");
        // Nenhuma face com fita fica em y = 0 (a borda C1 foi tomada).
        assert!(
            com_fita
                .iter()
                .all(|&i| { m.vertices_do_triangulo(i).iter().any(|p| p[1].abs() > 1e-9) })
        );
    }

    #[test]
    fn chapa_com_recorte_retangular_e_a_malha_por_partes_de_antes() {
        // Recorte de canto retangular, sem chanfro: a malha sai pelo caminho de antes, ponto por
        // ponto, como `caixa_de_partes_veio` com as partes retangulares.
        let retangulo = vec![(0.0, 0.0), (100.0, 0.0), (100.0, 150.0), (0.0, 150.0)];
        let projeto = projeto_com_chanfros(600.0, 400.0, &[(retangulo, false)], false);
        let chapa = projeto
            .chapas()
            .iter()
            .next()
            .map(|(_, c)| c.clone())
            .expect("chapa");
        let movel = projeto.obter(chapa.movel).expect("móvel");
        let t = movel.posicao.compor(&chapa.posicao);
        let partes: Vec<[f64; 4]> = chapa
            .partes_retangulares()
            .iter()
            .map(|p| p.map(|m| m.mm()))
            .collect();
        let antiga = MalhaMundo::caixa_de_partes_veio(
            &t,
            chapa.comprimento.mm(),
            chapa.largura.mm(),
            chapa.espessura.mm(),
            &partes,
            cor_na_cena(
                projeto.obter(chapa.material),
                &ImagensDoCatalogo::new(),
                &mut ChavesDasTexturas::new(),
            ),
            EixoLocal::do_veio(chapa.veio),
        );
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let m = &cena.objetos[0].malha;
        assert_eq!(m.posicoes, antiga.posicoes);
        assert_eq!(m.triangulos, antiga.triangulos);
    }

    /// O material cinza de sRGB 0,5 (como o leitor de .skp e o glTF o entregam) aparece como 128 na
    /// malha do mundo, que é o que a vista desenha. Prova o **consumidor** (a vista multiplica por
    /// 255), não o formato: a conversão do glTF e do .skp é provada em `gltf_montado.rs` e em
    /// `leitor_skp/tests/gerados.rs`.
    #[test]
    fn material_cinza_de_srgb_meio_aparece_como_128_na_vista() {
        use importador::candidatas::Triangulo;
        use importador::cena::{
            CenaBruta, Eixo, Formato, Malha, Material, NoBruto, Opcoes, montar,
        };
        let v = [
            [0.0, 0.0, 0.0],
            [600.0, 0.0, 0.0],
            [600.0, 400.0, 0.0],
            [0.0, 400.0, 0.0],
        ];
        let triangulos = vec![Triangulo {
            posicoes: [v[0], v[1], v[2]],
            uvs: None,
            uv_para_veio: true,
            material: Some(0),
        }];
        let identidade = [
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ];
        let bruta = CenaBruta {
            formato: Formato::Obj,
            nos: vec![NoBruto {
                nome: None,
                filhos: Vec::new(),
                matriz_local: identidade,
                malha: Some(0),
                extras: None,
            }],
            raizes: vec![0],
            malhas: vec![Malha {
                nome: None,
                triangulos,
                extras: None,
            }],
            materiais: vec![Material {
                nome: None,
                cor_base: [0.5, 0.5, 0.5, 1.0],
                textura_cor_base: None,
                opacidade: 1.0,
                vidro: false,
                extras: None,
            }],
            texturas: Vec::new(),
            mm_por_unidade: 1.0,
            unidade_informada: true,
            eixo_para_cima: Eixo::Z,
            avisos: Vec::new(),
            ocorrencias: Vec::new(),
            gerador: None,
            extras: None,
        };
        let cena = montar(bruta, &Opcoes::default()).unwrap();
        let partes = partes_da_importada(&cena);
        let cor = partes[0].malha.cores[0];
        assert_eq!(cor[3], 255);
        for canal in &cor[..3] {
            assert!((i32::from(*canal) - 128).abs() <= 1, "canal {canal}");
        }
    }

    // ---- Vãos nas paredes (3D): a parede é a caixa menos os vãos das aberturas.

    /// Área, em mm², de um triângulo no mundo.
    fn area_do_triangulo(p: [V3; 3]) -> f64 {
        let c = cruz(subtrair(p[1], p[0]), subtrair(p[2], p[0]));
        0.5 * (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt()
    }

    fn centroide(p: [V3; 3]) -> V3 {
        [
            (p[0][0] + p[1][0] + p[2][0]) / 3.0,
            (p[0][1] + p[1][1] + p[2][1]) / 3.0,
            (p[0][2] + p[1][2] + p[2][2]) / 3.0,
        ]
    }

    /// Os triângulos de uma face larga da parede, pela normal no mundo: `sinal` = -1.0 é a de trás (y = 0,
    /// normal -n) e 1.0 a da frente (y = espessura). Na parede de `projeto_com_parede_e_aberturas` (eixo
    /// em +x), a espessura é o eixo y.
    fn triangulos_da_face(malha: &MalhaMundo, sinal: f64) -> Vec<[V3; 3]> {
        (0..malha.triangulos.len())
            .filter(|i| malha.normal_do_triangulo(*i)[1] * sinal > 0.5)
            .map(|i| malha.vertices_do_triangulo(i))
            .collect()
    }

    /// Projeto com uma parede de `comprimento` x `altura` (espessura 150, eixo no início, da origem
    /// para +x, sem material) e as aberturas `(tipo, posição, largura, altura, peitoril)` nela.
    fn projeto_com_parede_e_aberturas(
        comprimento: f64,
        altura: f64,
        aberturas: &[(modelo::TipoAbertura, f64, f64, f64, f64)],
    ) -> (Projeto, Id<Parede>) {
        let mut projeto = Projeto::novo("paredes com vãos");
        let (parede, _) = projeto
            .transacao("parede com vãos", |tx| {
                let ambiente = tx.inserir(modelo::Ambiente {
                    codigo: 1,
                    nome: "Sala".into(),
                    pe_direito: altura,
                    ordem: 1,
                    nivel: None,
                    etiquetas: vec![],
                });
                let parede = tx.inserir(modelo::Parede {
                    ambiente,
                    nivel: None,
                    inicio: PontoPlanta { x: 0.0, y: 0.0 },
                    fim: PontoPlanta {
                        x: comprimento,
                        y: 0.0,
                    },
                    espessura: 150.0,
                    altura,
                    lado_referencia: LadoReferencia::Esquerdo,
                    fase: modelo::Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
                for &(tipo, posicao, largura, alt, peitoril) in aberturas {
                    tx.inserir(modelo::Abertura {
                        parede,
                        tipo,
                        posicao,
                        largura,
                        altura: alt,
                        peitoril,
                        sentido: None,
                        detalhe: None,
                        fase: modelo::Fase::Existente,
                        etiquetas: vec![],
                    });
                }
                Ok(parede)
            })
            .expect("transacao");
        (projeto, parede)
    }

    fn objeto_da_parede(cena: &CenaVista, parede: Id<Parede>) -> &ObjetoVista {
        cena.objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Parede { parede })
            .expect("parede na cena 3D")
    }

    /// PR 8: a porta e a janela de cada abertura são uma esquadria 3D no vão; o vão sem folha não tem.
    #[test]
    fn esquadria_so_para_porta_e_janela_e_nao_para_o_vao() {
        let (projeto, _parede) = projeto_com_parede_e_aberturas(
            4000.0,
            2700.0,
            &[
                (modelo::TipoAbertura::Porta, 500.0, 800.0, 2100.0, 0.0),
                (modelo::TipoAbertura::Janela, 1600.0, 1200.0, 1200.0, 1000.0),
                (modelo::TipoAbertura::Vao, 3000.0, 600.0, 2700.0, 0.0),
            ],
        );
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let esquadrias: Vec<&ObjetoVista> = cena
            .objetos
            .iter()
            .filter(|o| matches!(o.referencia, ReferenciaObjeto::Abertura { .. }))
            .collect();
        assert_eq!(esquadrias.len(), 2, "porta e janela, não o vão");
        for o in esquadrias {
            assert!(!o.malha.triangulos.is_empty());
            assert!(fechada(&o.malha), "a esquadria é malha fechada");
        }
    }

    /// A esquadria fica dentro da caixa da parede: a caixa da obra (colisão, encaixe, enquadramento) não
    /// muda por causa dela.
    #[test]
    fn esquadria_fica_dentro_da_caixa_da_parede() {
        let (projeto, parede) = projeto_com_parede_e_aberturas(
            4000.0,
            2700.0,
            &[
                (modelo::TipoAbertura::Porta, 500.0, 800.0, 2100.0, 0.0),
                (modelo::TipoAbertura::Janela, 1600.0, 1200.0, 1200.0, 1000.0),
            ],
        );
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let caixa_da_parede = objeto_da_parede(&cena, parede).caixa;
        let tol = 1e-6;
        for o in cena
            .objetos
            .iter()
            .filter(|o| matches!(o.referencia, ReferenciaObjeto::Abertura { .. }))
        {
            for p in &o.malha.posicoes {
                for k in 0..3 {
                    assert!(
                        p[k] >= caixa_da_parede.min[k] - tol
                            && p[k] <= caixa_da_parede.max[k] + tol,
                        "vértice {p:?} fora da caixa da parede no eixo {k}"
                    );
                }
            }
        }
    }

    /// PR 8: clicar na esquadria é clicar na abertura (a referência que a seleção usa), e a fase dela é a
    /// da abertura, como a da parede é a da parede.
    #[test]
    fn esquadria_referencia_a_abertura_e_segue_a_fase_dela() {
        let (projeto, _parede) = projeto_com_parede_e_aberturas(
            4000.0,
            2700.0,
            &[(modelo::TipoAbertura::Porta, 500.0, 800.0, 2100.0, 0.0)],
        );
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let (id_ab, ab) = projeto.aberturas().iter().next().expect("uma abertura");
        assert!(
            cena.objetos
                .iter()
                .any(|o| o.referencia == ReferenciaObjeto::Abertura { abertura: id_ab }),
            "a esquadria aponta para a abertura dela"
        );
        assert_eq!(
            crate::reforma::fase_do_objeto(
                &projeto,
                &ReferenciaObjeto::Abertura { abertura: id_ab }
            ),
            Some(ab.fase)
        );
    }

    /// M5 (revisão do PR 8): a esquadria sai com o nome do tipo ("Porta" ou "Janela") e com as medidas dela
    /// (largura, espessura da parede e altura), para o JSON da IA.
    #[test]
    fn esquadria_leva_o_nome_do_tipo_e_as_medidas_proprias() {
        let (projeto, _parede) = projeto_com_parede_e_aberturas(
            4000.0,
            2700.0,
            &[
                (modelo::TipoAbertura::Porta, 500.0, 800.0, 2100.0, 0.0),
                (modelo::TipoAbertura::Janela, 1600.0, 1200.0, 1200.0, 1000.0),
            ],
        );
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let de = |tipo: modelo::TipoAbertura| {
            let (id_ab, _) = projeto
                .aberturas()
                .iter()
                .find(|(_, a)| a.tipo == tipo)
                .expect("a abertura");
            cena.objetos
                .iter()
                .find(|o| o.referencia == ReferenciaObjeto::Abertura { abertura: id_ab })
                .expect("a esquadria")
                .clone()
        };
        let porta = de(modelo::TipoAbertura::Porta);
        assert_eq!(porta.nome, "Porta");
        assert_eq!(porta.dimensoes_mm, Some([800.0, 150.0, 2100.0]));
        let janela = de(modelo::TipoAbertura::Janela);
        assert_eq!(janela.nome, "Janela");
        assert_eq!(janela.dimensoes_mm, Some([1200.0, 150.0, 1200.0]));
    }

    /// M8 (revisão do PR 8): projeto sem aberturas tem a mesma cena de antes: só a parede, sem esquadria, e
    /// a malha dela é a caixa de 12 triângulos (a montagem das esquadrias não mexe nela).
    #[test]
    fn projeto_sem_aberturas_tem_so_a_parede_com_a_malha_de_antes() {
        let (projeto, parede) = projeto_com_parede_e_aberturas(4000.0, 2700.0, &[]);
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        assert_eq!(cena.objetos.len(), 1, "só a parede");
        assert!(
            !cena
                .objetos
                .iter()
                .any(|o| matches!(o.referencia, ReferenciaObjeto::Abertura { .. })),
            "nenhuma esquadria sem abertura"
        );
        let obj = objeto_da_parede(&cena, parede);
        assert_eq!(obj.malha.triangulos.len(), 12, "parede sem vão é uma caixa");
        assert!(fechada(&obj.malha));
        let outra = CenaVista::montar(&projeto, &CenasImportadas::new());
        assert_eq!(
            outra.objetos[0].malha, obj.malha,
            "a montagem é a mesma nas duas vezes"
        );
    }

    /// M3 (revisão do PR 8): a malha do corte 2D não leva as dobradiças, as maçanetas e os pinos da porta; a
    /// 3D leva. A janela, sem ferragem, sai igual.
    #[test]
    fn malha_do_corte_da_porta_nao_leva_ferragem_e_a_janela_sai_igual() {
        let (projeto, _parede) = projeto_com_parede_e_aberturas(
            4000.0,
            2700.0,
            &[
                (modelo::TipoAbertura::Porta, 500.0, 800.0, 2100.0, 0.0),
                (modelo::TipoAbertura::Janela, 1600.0, 1200.0, 1200.0, 1000.0),
            ],
        );
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let esquadria_de = |tipo: modelo::TipoAbertura| {
            let (id_ab, _) = projeto
                .aberturas()
                .iter()
                .find(|(_, a)| a.tipo == tipo)
                .expect("a abertura");
            cena.objetos
                .iter()
                .find(|o| o.referencia == ReferenciaObjeto::Abertura { abertura: id_ab })
                .expect("a esquadria")
        };
        let metal = Aparencia::opaca("Metal", COR_METAL, 0.35, 1.0);
        let id_metal = cena
            .aparencias
            .iter()
            .position(|a| *a == metal)
            .map(|i| i as IdAparencia + 1)
            .expect("a porta tem ferragem na 3D");
        let porta = esquadria_de(modelo::TipoAbertura::Porta);
        assert!(
            porta.malha.aparencias.contains(&id_metal),
            "a 3D leva a ferragem"
        );
        let corte = cena.malha_do_corte(porta);
        assert!(corte.triangulos.len() < porta.malha.triangulos.len());
        assert!(corte.aparencias.iter().all(|a| *a != id_metal));
        let janela = esquadria_de(modelo::TipoAbertura::Janela);
        assert_eq!(
            cena.malha_do_corte(janela).triangulos.len(),
            janela.malha.triangulos.len(),
            "a janela não tem ferragem: sai igual"
        );
    }

    /// M1 (revisão do PR 8): a porta que passa da parede por fração de milímetro ganha a esquadria, no vão
    /// que a parede recorta (sem buraco e sem perder a esquadria por tolerância própria).
    #[test]
    fn esquadria_de_porta_que_passa_fracao_de_milimetro_da_parede_existe_e_fica_no_vao() {
        let (projeto, _parede) = projeto_com_parede_e_aberturas(
            4000.0,
            2700.0,
            &[(modelo::TipoAbertura::Porta, 3200.3, 800.0, 2100.0, 0.0)],
        );
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let (id_ab, _) = projeto.aberturas().iter().next().expect("a porta");
        let esquadria = cena
            .objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Abertura { abertura: id_ab })
            .expect("a porta de 0,3 mm a mais ainda tem esquadria");
        for &i in esquadria.malha.triangulos.iter().flatten() {
            let x = esquadria.malha.posicoes[i as usize][0];
            assert!(
                (3200.3 - 1e-6..=4000.0 + 1e-6).contains(&x),
                "a esquadria sai do vão que a parede recortou: x={x}"
            );
        }
    }

    /// Na parede de `comprimento` x `altura`, o mundo tem x = posição ao longo do eixo e z = altura.
    /// Um centro de triângulo dentro do vão (aberto nos dois lados) não pode existir.
    fn sem_triangulo_dentro(faces: &[[V3; 3]], x0: f64, x1: f64, z0: f64, z1: f64) {
        for tri in faces {
            let c = centroide(*tri);
            assert!(
                !(c[0] > x0 && c[0] < x1 && c[2] > z0 && c[2] < z1),
                "triângulo no vão: centro {c:?}"
            );
        }
    }

    /// Soma das áreas dos triângulos cujo centro cai no retângulo aberto `(x0, x1) x (z0, z1)`.
    fn area_no_retangulo(faces: &[[V3; 3]], x0: f64, x1: f64, z0: f64, z1: f64) -> f64 {
        faces
            .iter()
            .filter(|tri| {
                let c = centroide(**tri);
                c[0] > x0 && c[0] < x1 && c[2] > z0 && c[2] < z1
            })
            .map(|tri| area_do_triangulo(*tri))
            .sum()
    }

    #[test]
    fn porta_tira_a_area_do_vao_das_duas_faces_da_parede() {
        let (projeto, parede) = projeto_com_parede_e_aberturas(
            4000.0,
            2700.0,
            &[(modelo::TipoAbertura::Porta, 1000.0, 800.0, 2100.0, 0.0)],
        );
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let obj = objeto_da_parede(&cena, parede);
        assert!(
            fechada(&obj.malha),
            "a casca da porta tem aresta que não fecha"
        );
        let esperada = 4000.0 * 2700.0 - 800.0 * 2100.0;
        for sinal in [-1.0, 1.0] {
            let faces = triangulos_da_face(&obj.malha, sinal);
            let area: f64 = faces.iter().map(|t| area_do_triangulo(*t)).sum();
            assert!(
                (area - esperada).abs() < 1e-3,
                "face {sinal}: {area} != {esperada}"
            );
            sem_triangulo_dentro(&faces, 1000.0, 1800.0, 0.0, 2100.0);
        }
    }

    #[test]
    fn janela_com_peitoril_deixa_peitoril_e_verga_e_o_vao_vazio() {
        let (projeto, parede) = projeto_com_parede_e_aberturas(
            4000.0,
            2700.0,
            &[(modelo::TipoAbertura::Janela, 1000.0, 1200.0, 1200.0, 1000.0)],
        );
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let obj = objeto_da_parede(&cena, parede);
        assert!(
            fechada(&obj.malha),
            "a casca da janela tem aresta que não fecha"
        );
        for sinal in [-1.0, 1.0] {
            let faces = triangulos_da_face(&obj.malha, sinal);
            let area: f64 = faces.iter().map(|t| area_do_triangulo(*t)).sum();
            assert!((area - (4000.0 * 2700.0 - 1200.0 * 1200.0)).abs() < 1e-3);
            // Peitoril (0 a 1000) e verga (2200 a 2700), só no trecho da janela.
            let peitoril = area_no_retangulo(&faces, 1000.0, 2200.0, 0.0, 1000.0);
            assert!(
                (peitoril - 1200.0 * 1000.0).abs() < 1e-3,
                "peitoril {peitoril}"
            );
            let verga = area_no_retangulo(&faces, 1000.0, 2200.0, 2200.0, 2700.0);
            assert!((verga - 1200.0 * 500.0).abs() < 1e-3, "verga {verga}");
            // O vão em si não tem face.
            sem_triangulo_dentro(&faces, 1000.0, 2200.0, 1000.0, 2200.0);
        }
    }

    #[test]
    fn mudanca_na_planta_aparece_na_cena_seguinte() {
        let (mut projeto, parede) = projeto_com_parede_e_aberturas(4000.0, 2700.0, &[]);
        let antes = CenaVista::montar(&projeto, &CenasImportadas::new());
        let area_cheia: f64 = triangulos_da_face(&objeto_da_parede(&antes, parede).malha, -1.0)
            .iter()
            .map(|t| area_do_triangulo(*t))
            .sum();
        assert!((area_cheia - 4000.0 * 2700.0).abs() < 1e-3);
        // Abertura criada depois, como a planta faz: a cena seguinte já tem o vão.
        projeto
            .transacao("porta", |tx| {
                tx.inserir(modelo::Abertura {
                    parede,
                    tipo: modelo::TipoAbertura::Porta,
                    posicao: 500.0,
                    largura: 900.0,
                    altura: 2100.0,
                    peitoril: 0.0,
                    sentido: None,
                    detalhe: None,
                    fase: modelo::Fase::Existente,
                    etiquetas: vec![],
                });
                Ok(())
            })
            .expect("transacao");
        let depois = CenaVista::montar(&projeto, &CenasImportadas::new());
        let faces = triangulos_da_face(&objeto_da_parede(&depois, parede).malha, -1.0);
        let area: f64 = faces.iter().map(|t| area_do_triangulo(*t)).sum();
        assert!((area - (4000.0 * 2700.0 - 900.0 * 2100.0)).abs() < 1e-3);
    }

    #[test]
    fn parede_coberta_por_um_vao_so_nao_tem_triangulos_e_nao_quebra_a_cena() {
        // Um vão que cobre a parede inteira: a parede some da malha, mas o objeto continua na cena
        // (para a seleção de quem o tem) e a montagem não entra em pânico.
        let (projeto, parede) = projeto_com_parede_e_aberturas(
            4000.0,
            2700.0,
            &[(modelo::TipoAbertura::Vao, 0.0, 4000.0, 2700.0, 0.0)],
        );
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let obj = objeto_da_parede(&cena, parede);
        assert!(obj.malha.triangulos.is_empty());
    }

    #[test]
    fn parede_com_vao_tem_so_a_casca_sem_faces_internas() {
        // Parede 4000 × 2700 (espessura 150), janela 1200 × 1200 com peitoril 1000. A casca: as duas
        // faces largas (c·h − vão, cada), topo e base (c·e, cada), as pontas (e·h, cada) e os requadros
        // (peitoril, verga e as duas jambas: 1200 × 150 cada). Faces internas (o par de costas dentro da
        // parede, que a grade de caixas punha) somariam 2,58 m² a mais.
        let (projeto, parede) = projeto_com_parede_e_aberturas(
            4000.0,
            2700.0,
            &[(modelo::TipoAbertura::Janela, 1000.0, 1200.0, 1200.0, 1000.0)],
        );
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let malha = &objeto_da_parede(&cena, parede).malha;
        assert!(
            fechada(malha),
            "a casca com janela tem aresta que não fecha"
        );
        let area: f64 = (0..malha.triangulos.len())
            .map(|i| area_do_triangulo(malha.vertices_do_triangulo(i)))
            .sum();
        let esperada = 2.0 * (4000.0 * 2700.0 - 1200.0 * 1200.0)
            + 2.0 * 4000.0 * 150.0
            + 2.0 * 150.0 * 2700.0
            + 4.0 * 1200.0 * 150.0;
        assert!(
            (area - esperada).abs() < 1e-3 * esperada,
            "área {area:.0} mm², esperada {esperada:.0} mm² (a diferença é face interna)"
        );
    }

    #[test]
    fn arestas_do_contorno_nao_atravessam_o_vao() {
        // Nenhum ponto médio de aresta cai dentro de um vão, nem sobre o chão ou o teto que o vão corta
        // (a porta no chão, o vão até o topo, os vãos sobrepostos). Com a grade antiga, a porta tinha
        // quatro arestas no vão: a linha do chão atravessando, e as do contorno de cada vão.
        fn arestas_no_vao(malha: &MalhaMundo, vaos: &[(f64, f64, f64, f64)], altura: f64) -> usize {
            let tol = 1e-3;
            malha
                .arestas
                .iter()
                .filter(|a| {
                    let (p, q) = (malha.posicoes[a[0] as usize], malha.posicoes[a[1] as usize]);
                    let m = [
                        (p[0] + q[0]) / 2.0,
                        (p[1] + q[1]) / 2.0,
                        (p[2] + q[2]) / 2.0,
                    ];
                    vaos.iter().any(|&(x0, x1, z0, z1)| {
                        let no_meio = m[0] > x0 + tol && m[0] < x1 - tol;
                        let dentro = no_meio && m[2] > z0 + tol && m[2] < z1 - tol;
                        let chao = no_meio && m[2].abs() < tol && z0 < tol;
                        let teto = no_meio && (m[2] - altura).abs() < tol && z1 > altura - tol;
                        dentro || chao || teto
                    })
                })
                .count()
        }
        // (aberturas da parede, retângulos esperados em (x0, x1, z0, z1)).
        type Caso<'a> = (
            &'a [(modelo::TipoAbertura, f64, f64, f64, f64)],
            Vec<(f64, f64, f64, f64)>,
        );
        let casos: [Caso<'_>; 3] = [
            // Porta no chão: 1000..1800 em x, de 0 a 2100.
            (
                &[(modelo::TipoAbertura::Porta, 1000.0, 800.0, 2100.0, 0.0)],
                vec![(1000.0, 1800.0, 0.0, 2100.0)],
            ),
            // Janela até o teto: de 1000 a 1800 em x, de 1000 a 2700 em z.
            (
                &[(modelo::TipoAbertura::Janela, 1000.0, 800.0, 1700.0, 1000.0)],
                vec![(1000.0, 1800.0, 1000.0, 2700.0)],
            ),
            // Duas janelas sobrepostas em x (1000..2200 e 1800..3000).
            (
                &[
                    (modelo::TipoAbertura::Janela, 1000.0, 1200.0, 1200.0, 1000.0),
                    (modelo::TipoAbertura::Janela, 1800.0, 1200.0, 800.0, 1200.0),
                ],
                vec![
                    (1000.0, 2200.0, 1000.0, 2200.0),
                    (1800.0, 3000.0, 1200.0, 2000.0),
                ],
            ),
        ];
        for (aberturas, vaos) in casos {
            let (projeto, parede) = projeto_com_parede_e_aberturas(4000.0, 2700.0, aberturas);
            let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
            let malha = &objeto_da_parede(&cena, parede).malha;
            assert!(fechada(malha), "aberturas {aberturas:?}: casca não fecha");
            assert_eq!(
                arestas_no_vao(malha, &vaos, 2700.0),
                0,
                "aberturas {aberturas:?}"
            );
        }
    }

    #[test]
    fn muitos_vaos_numa_parede_longa_geram_triangulos_proporcionais_aos_vaos() {
        // 40 janelas de larguras e alturas diferentes numa parede de 20 m: a casca tem um número de
        // triângulos da ordem do número de vãos (a grade de células dava cerca de 60 mil), e a área é a
        // casca exata (as duas faces largas, topo, base, pontas e os quatro requadros de cada vão).
        let aberturas: Vec<(modelo::TipoAbertura, f64, f64, f64, f64)> = (0..40)
            .map(|i| {
                (
                    modelo::TipoAbertura::Janela,
                    200.0 + f64::from(i) * 480.0,
                    400.0,
                    600.0 + f64::from(i % 7) * 100.0,
                    300.0 + f64::from(i % 5) * 200.0,
                )
            })
            .collect();
        let (projeto, parede) = projeto_com_parede_e_aberturas(20000.0, 2700.0, &aberturas);
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let malha = &objeto_da_parede(&cena, parede).malha;
        assert!(fechada(malha), "muitos vãos: casca não fecha");
        let n = malha.triangulos.len();
        assert!(
            n <= 100 * aberturas.len(),
            "{n} triângulos para {} vãos",
            aberturas.len()
        );
        let area: f64 = (0..n)
            .map(|i| area_do_triangulo(malha.vertices_do_triangulo(i)))
            .sum();
        let vaos_area: f64 = aberturas.iter().map(|a| a.2 * a.3).sum();
        let requadros: f64 = aberturas
            .iter()
            .map(|a| 2.0 * a.2 * 150.0 + 2.0 * a.3 * 150.0)
            .sum();
        let esperada = 2.0 * (20000.0 * 2700.0 - vaos_area)
            + 2.0 * 20000.0 * 150.0
            + 2.0 * 150.0 * 2700.0
            + requadros;
        assert!(
            (area - esperada).abs() < 1e-6 * esperada,
            "área {area:.0} esperada {esperada:.0}"
        );
    }

    #[test]
    fn uv_da_face_com_vao_segue_pela_parede_inteira() {
        // O veio é o do eixo da parede: o UV da face y = 0 é (x, z) em mm, em qualquer trecho.
        let (projeto, parede) = projeto_com_parede_e_aberturas(
            4000.0,
            2700.0,
            &[(modelo::TipoAbertura::Janela, 1000.0, 1200.0, 1200.0, 1000.0)],
        );
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let malha = &objeto_da_parede(&cena, parede).malha;
        assert!(fechada(malha), "uv com vão: casca não fecha");
        let mut conferidos = 0;
        for i in triangulos_da_face_larga(malha, [0.0, 1.0, 0.0], -1.0) {
            let uvs = malha.uvs[i];
            for (k, p) in malha.vertices_do_triangulo(i).iter().enumerate() {
                assert!(
                    (f64::from(uvs[k][0]) - p[0]).abs() < 1e-3,
                    "u {uvs:?} {p:?}"
                );
                assert!(
                    (f64::from(uvs[k][1]) - p[2]).abs() < 1e-3,
                    "v {uvs:?} {p:?}"
                );
                conferidos += 1;
            }
        }
        assert!(conferidos > 0);
    }

    #[test]
    fn caixa_p99_de_arquivo_y_para_cima_vira_z_para_cima() {
        // glTF (Y para cima): um abajur de 2 m em pé. No arquivo, a altura está no eixo Y.
        let mut importada = cena_de_dois_corpos(1.0);
        importada.eixo_para_cima = importador::cena::Eixo::Y;
        let no_arquivo = [-250.0, 0.0, -250.0, 250.0, 2000.0, 250.0];
        let na_vista = caixa_p99_no_espaco_da_vista(&importada, no_arquivo);
        assert!((na_vista[2] - 0.0).abs() < 1e-9, "{na_vista:?}");
        assert!((na_vista[5] - 2000.0).abs() < 1e-9, "{na_vista:?}");
        assert!((na_vista[1] + 250.0).abs() < 1e-9 && (na_vista[4] - 250.0).abs() < 1e-9);
        assert!((na_vista[0] + 250.0).abs() < 1e-9 && (na_vista[3] - 250.0).abs() < 1e-9);
        // Com o eixo Z, a caixa fica como está.
        importada.eixo_para_cima = importador::cena::Eixo::Z;
        assert_eq!(
            caixa_p99_no_espaco_da_vista(&importada, no_arquivo),
            no_arquivo
        );
    }

    #[test]
    fn caixa_com_vaos_com_medida_negativa_ou_zero_nao_entra_em_panico() {
        // S7: o `clamp` dos vãos entra em pânico quando o limite fica abaixo do mínimo (comprimento ou
        // espessura negativos). Sem medida positiva não há parede para desenhar: malha vazia.
        let t = modelo::Transformacao::identidade();
        let vaos = [[100.0, 200.0, 0.0, 500.0]];
        let cor = [200, 200, 200, 255];
        for (c, e) in [
            (-100.0, 150.0),
            (1000.0, -150.0),
            (-1.0, -1.0),
            (0.0, 150.0),
            (1000.0, 0.0),
            (f64::NAN, 150.0),
            (1000.0, f64::NAN),
        ] {
            let m = MalhaMundo::caixa_com_vaos_veio(&t, c, 150.0, e, &vaos, cor, EixoLocal::X);
            assert!(
                m.triangulos.is_empty(),
                "c={c} e={e}: {} triângulos",
                m.triangulos.len()
            );
        }
    }

    #[test]
    fn vao_sem_medida_valida_nao_recorta_e_nao_inventa() {
        let (projeto, parede) = projeto_com_parede_e_aberturas(4000.0, 2700.0, &[]);
        let comprimento = 4000.0;
        let altura = projeto.paredes().obter(parede).expect("parede").altura;
        let com = |largura: f64, alt: f64, peitoril: f64| {
            let ab = modelo::Abertura {
                parede,
                tipo: modelo::TipoAbertura::Porta,
                posicao: 500.0,
                largura,
                altura: alt,
                peitoril,
                sentido: None,
                detalhe: None,
                fase: modelo::Fase::Existente,
                etiquetas: vec![],
            };
            recortes_da_parede(comprimento, altura, &[&ab])
        };
        assert!(com(900.0, f64::NAN, 0.0).is_empty());
        assert!(com(900.0, 0.0, 0.0).is_empty());
        assert!(com(0.0, 2100.0, 0.0).is_empty());
        assert!(com(900.0, 2100.0, f64::INFINITY).is_empty());
        // Peitoril acima da parede: não há o que recortar.
        assert!(com(900.0, 2100.0, 2800.0).is_empty());
        // Com medida, o recorte sai, cortado à parede.
        assert_eq!(com(900.0, 2100.0, 0.0), vec![[500.0, 1400.0, 0.0, 2100.0]]);
        assert_eq!(com(900.0, 3000.0, 0.0), vec![[500.0, 1400.0, 0.0, 2700.0]]);
    }
}

/// Os vãos de uma parede, no plano dela, para [`MalhaMundo::caixa_com_vaos_veio`]: `[s0, s1, base,
/// topo]`, com `s` ao longo do eixo (a partir do início) e `z` acima da base da parede, já cortados
/// ao comprimento e à altura da parede. Abertura com número que não é finito, sem largura ou altura
/// positivas, ou sem trecho dentro da parede, não recorta: nunca se inventa medida. A marca "A
/// DEFINIR" de altura ou de peitoril não muda nada aqui: vale a medida gravada no modelo (a que o
/// perfil deu, a mesma que o quantitativo usa).
fn recortes_da_parede(comprimento: f64, altura: f64, aberturas: &[&Abertura]) -> Vec<[f64; 4]> {
    let mut vaos = Vec::new();
    for ab in aberturas {
        let numeros = [ab.posicao, ab.largura, ab.altura, ab.peitoril];
        if !numeros.iter().all(|v| v.is_finite()) || ab.largura <= 0.0 || ab.altura <= 0.0 {
            continue;
        }
        let s0 = ab.posicao.max(0.0);
        let s1 = (ab.posicao + ab.largura).min(comprimento);
        let base = ab.peitoril.max(0.0);
        let topo = (ab.peitoril + ab.altura).min(altura);
        if s1 - s0 <= 1e-6 || topo - base <= 1e-6 {
            continue;
        }
        vaos.push([s0, s1, base, topo]);
    }
    vaos
}

/// As texturas de decorações importadas (a imagem do modelo, vinda do importador): uma textura por
/// imagem, a aparência com `textura_cor`, os UV normalizados e a cor do material como reserva.
#[cfg(test)]
mod testes_texturas_de_decoracao {
    use super::*;
    use importador::recursos::RecursosEmMemoria;
    use importador::{Formato, Opcoes, ler_bytes};
    use modelo::{Ambiente, Recurso};

    /// Um quadrado de 600 x 400 mm com material "Madeira" (cor 0,5 / 0,25 / 0,125) e imagem
    /// `madeira.jpg`. O `vt` do vértice de baixo é 0,2: com `v` invertido, a cena guarda 0,8.
    const OBJ_TEXTURIZADO: &str = "mtllib m.mtl\nusemtl Madeira\n\
        v 0 0 0\nv 600 0 0\nv 600 400 0\nv 0 400 0\n\
        vt 0 0.2\nvt 1 0.2\nvt 1 1\nvt 0 1\n\
        f 1/1 2/2 3/3\nf 1/1 3/3 4/4\n";
    const MTL_TEXTURIZADO: &str = "newmtl Madeira\nKd 0.5 0.25 0.125\nmap_Kd madeira.jpg\n";
    /// Assinatura de JPEG: o importador só confere o formato; o desenho é que decodifica.
    const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0imagem de teste";

    fn importada(com_imagem: bool) -> CenaImportada {
        let mut recursos = RecursosEmMemoria::novo().com("m.mtl", MTL_TEXTURIZADO);
        if com_imagem {
            recursos = recursos.com("madeira.jpg", JPEG);
        }
        ler_bytes(
            Formato::Obj,
            OBJ_TEXTURIZADO.as_bytes(),
            &recursos,
            &Opcoes::default(),
        )
        .unwrap()
    }

    /// Um projeto com `quantas` decorações do mesmo recurso (sem mm próprio: a cena do arquivo).
    fn projeto_com_decoracoes(quantas: usize) -> (Projeto, Vec<Id<ObjetoMalha>>, Id<Recurso>) {
        let mut projeto = Projeto::novo("p");
        let (ids, recurso) = projeto
            .transacao("decoracoes", |tx| {
                let recurso = tx.inserir(Recurso {
                    hash: "h".into(),
                    extensao: "obj".into(),
                    nome_original: "madeira.obj".into(),
                });
                let ambiente = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "A".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                let ids: Vec<Id<ObjetoMalha>> = (0..quantas)
                    .map(|i| {
                        tx.inserir(ObjetoMalha {
                            credito: None,
                            parametrico: None,
                            ambiente,
                            recurso,
                            nome: format!("cópia {i}"),
                            posicao: Transformacao::identidade(),
                            dicas: None,
                            etiquetas: vec![],
                            partes_ocultas: vec![],
                            mm_por_unidade: None,
                            impressoes_das_partes: vec![],
                            quarentena: None,
                            partes_em_quarentena: Vec::new(),
                            impressoes_das_partes_em_quarentena: Vec::new(),
                            liberado_pela_pessoa: false,
                            recurso_original: None,
                            arquivo_original: None,
                            laudo: None,
                        })
                    })
                    .collect();
                Ok((ids, recurso))
            })
            .unwrap()
            .0;
        (projeto, ids, recurso)
    }

    fn cenas_com(recurso: Id<Recurso>, importada: CenaImportada) -> CenasImportadas {
        let mut cenas = CenasImportadas::new();
        cenas.insert(ChaveCena::nova(recurso, None), Arc::new(importada));
        cenas
    }

    #[test]
    fn decoracao_com_imagem_vira_aparencia_com_textura_e_uv_normalizado() {
        let (projeto, _, recurso) = projeto_com_decoracoes(1);
        let cenas = cenas_com(recurso, importada(true));
        let cena = CenaVista::montar(&projeto, &cenas);
        assert_eq!(cena.objetos.len(), 1);
        assert_eq!(cena.texturas.len(), 1, "uma imagem, uma textura");
        assert_eq!(cena.texturas[0].tamanho_mm, [1.0, 1.0]);
        let malha = &cena.objetos[0].malha;
        assert_eq!(malha.uvs.len(), malha.triangulos.len());
        for i in 0..malha.triangulos.len() {
            let a = cena.aparencia(malha.aparencia_do_triangulo(i)).unwrap();
            assert_eq!(a.textura_cor, Some(0), "triângulo {i}");
        }
        // Normalizado: cada canto entre 0 e 1, e o `v` de baixo (0,2 no arquivo) virou 0,8.
        let cantos: Vec<[f32; 2]> = malha.uvs.iter().flatten().copied().collect();
        assert!(
            cantos
                .iter()
                .all(|uv| (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]))
        );
        assert!(
            cantos
                .iter()
                .any(|uv| (uv[0] - 0.0).abs() < 1e-6 && (uv[1] - 0.8).abs() < 1e-6)
        );
        // O `vt 1 1` (canto de cima à direita) vira (1, 0).
        assert!(
            cantos
                .iter()
                .any(|uv| (uv[0] - 1.0).abs() < 1e-6 && (uv[1] - 0.0).abs() < 1e-6)
        );
    }

    #[test]
    fn duas_copias_da_mesma_imagem_usam_uma_textura() {
        let (projeto, _, recurso) = projeto_com_decoracoes(2);
        let cenas = cenas_com(recurso, importada(true));
        let cena = CenaVista::montar(&projeto, &cenas);
        assert_eq!(cena.objetos.len(), 2);
        assert_eq!(cena.texturas.len(), 1, "as cópias dividem a imagem");
        for objeto in &cena.objetos {
            let a = cena
                .aparencia(objeto.malha.aparencia_do_triangulo(0))
                .unwrap();
            assert_eq!(a.textura_cor, Some(0));
        }
    }

    #[test]
    fn a_lista_de_uv_so_existe_com_textura_e_fica_alinhada_aos_triangulos() {
        let tri = |x: f64| [[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 1.0, 0.0]];
        let uv = [[0.1, 0.2], [0.3, 0.4], [0.5, 0.6]];
        let sem = MalhaMundo::de_sopa_com_uvs([
            (tri(0.0), [1, 2, 3, 255], 0, None),
            (tri(10.0), [1, 2, 3, 255], 0, None),
        ]);
        assert!(sem.uvs.is_empty(), "sem textura, nenhuma lista de UV");
        // O do meio é o único texturizado: os outros dois levam zeros, na ordem dos triângulos.
        let com = MalhaMundo::de_sopa_com_uvs([
            (tri(0.0), [1, 2, 3, 255], 0, None),
            (tri(10.0), [1, 2, 3, 255], 0, Some(uv)),
            (tri(20.0), [1, 2, 3, 255], 0, None),
        ]);
        assert_eq!(com.uvs.len(), com.triangulos.len());
        assert_eq!(com.uvs[0], [[0.0; 2]; 3]);
        assert_eq!(com.uvs[1], uv);
        assert_eq!(com.uvs[2], [[0.0; 2]; 3]);
    }

    /// A chave (FNV) da imagem da primeira textura da cena.
    fn chave_da_primeira_textura(cena: &CenaVista) -> u64 {
        match &cena.texturas[0].fonte {
            crate::realista::texturas::FonteTextura::Imagem(i) => i.chave,
            outra => panic!("textura que não é foto: {outra:?}"),
        }
    }

    #[test]
    fn a_chave_da_imagem_nao_se_recalcula_entre_montagens() {
        let (projeto, _, recurso) = projeto_com_decoracoes(1);
        let mut chaves = ChavesDasTexturas::new();
        let cenas = cenas_com(recurso, importada(true));
        let primeira = CenaVista::montar_com_cache(
            &projeto,
            &cenas,
            &ImagensDoCatalogo::new(),
            &MalhasDoModeloLivre::new(),
            &mut chaves,
        );
        assert_eq!(chave_da_primeira_textura(&primeira), fnv1a64(JPEG));
        // Um valor sentinela no lugar da chave: a segunda montagem com a mesma imagem tem de usá-lo,
        // ou seja, não recalcula o FNV dos bytes.
        for (_, k) in chaves.values_mut() {
            *k = 42;
        }
        let segunda = CenaVista::montar_com_cache(
            &projeto,
            &cenas,
            &ImagensDoCatalogo::new(),
            &MalhasDoModeloLivre::new(),
            &mut chaves,
        );
        assert_eq!(chave_da_primeira_textura(&segunda), 42);
        // Outra imagem (outro `Arc`, mesmo recurso): a chave é refeita.
        let trocada = cenas_com(recurso, importada(true));
        let terceira = CenaVista::montar_com_cache(
            &projeto,
            &trocada,
            &ImagensDoCatalogo::new(),
            &MalhasDoModeloLivre::new(),
            &mut chaves,
        );
        assert_eq!(chave_da_primeira_textura(&terceira), fnv1a64(JPEG));
    }

    #[test]
    fn imagem_que_falta_fica_so_com_a_cor_do_material() {
        let (projeto, _, recurso) = projeto_com_decoracoes(1);
        let cenas = cenas_com(recurso, importada(false));
        let cena = CenaVista::montar(&projeto, &cenas);
        assert!(cena.texturas.is_empty());
        let malha = &cena.objetos[0].malha;
        assert!(malha.uvs.is_empty(), "sem textura, a malha não carrega UV");
        let a = cena.aparencia(malha.aparencia_do_triangulo(0)).unwrap();
        assert_eq!(a.textura_cor, None);
        // A cor do material (0,5 / 0,25 / 0,125 em sRGB) é a que aparece.
        assert_eq!(a.cor_base, [128, 64, 32, 255]);
    }

    #[test]
    fn uv_sem_veio_mantem_textura_na_vista() {
        let (projeto, _, recurso) = projeto_com_decoracoes(1);
        let mut imp = importada(true);
        for malha in &mut imp.malhas {
            for tri in &mut malha.triangulos {
                tri.uv_para_veio = false;
            }
        }
        let cenas = cenas_com(recurso, imp);
        let cena = CenaVista::montar(&projeto, &cenas);
        assert_eq!(cena.texturas.len(), 1);
        let malha = &cena.objetos[0].malha;
        assert_eq!(malha.uvs.len(), malha.triangulos.len());
        let a = cena.aparencia(malha.aparencia_do_triangulo(0)).unwrap();
        assert_eq!(a.textura_cor, Some(0));
    }

    #[test]
    fn cena_monta_pilar_viga_e_laje_com_abertura() {
        use modelo::{Fase, Laje, Nivel, PerfilPilar, Pilar, PontoPlanta, Projeto, Viga};

        let mut projeto = Projeto::novo("Estruturais 3D");
        let ((p1, p2, v1, l1), _) = projeto
            .transacao("estruturais", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 100.0,
                    pe_direito: 3000.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                let p1 = tx.inserir(Pilar {
                    nome: "P1".into(),
                    nivel,
                    ambiente: None,
                    material: None,
                    perfil: PerfilPilar::Retangular {
                        centro: PontoPlanta::novo(500.0, 500.0),
                        largura: 200.0,
                        profundidade: 300.0,
                        angulo_graus: 0.0,
                    },
                    elevacao_base: 0.0,
                    altura: 3000.0,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                let p2 = tx.inserir(Pilar {
                    nome: "P2".into(),
                    nivel,
                    ambiente: None,
                    material: None,
                    perfil: PerfilPilar::Circular {
                        centro: PontoPlanta::novo(2000.0, 500.0),
                        raio: 150.0,
                    },
                    elevacao_base: 0.0,
                    altura: 3000.0,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                let v1 = tx.inserir(Viga {
                    nome: "V1".into(),
                    nivel,
                    ambiente: None,
                    material: None,
                    inicio: PontoPlanta::novo(500.0, 500.0),
                    fim: PontoPlanta::novo(2000.0, 500.0),
                    largura: 200.0,
                    altura: 400.0,
                    elevacao_base: 2600.0,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                let l1 = tx.inserir(Laje {
                    nome: "L1".into(),
                    nivel,
                    ambiente: None,
                    material: None,
                    contorno: vec![
                        PontoPlanta::novo(0.0, 0.0),
                        PontoPlanta::novo(4000.0, 0.0),
                        PontoPlanta::novo(4000.0, 4000.0),
                        PontoPlanta::novo(0.0, 4000.0),
                    ],
                    aberturas: vec![vec![
                        PontoPlanta::novo(1000.0, 1000.0),
                        PontoPlanta::novo(2000.0, 1000.0),
                        PontoPlanta::novo(2000.0, 2000.0),
                        PontoPlanta::novo(1000.0, 2000.0),
                    ]],
                    elevacao_topo: 3000.0,
                    espessura: 150.0,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                Ok((p1, p2, v1, l1))
            })
            .expect("transacao");

        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        assert_eq!(cena.objetos.len(), 4);
        assert!(cena.id_de(ReferenciaObjeto::Pilar { pilar: p1 }).is_some());
        let obj_p2 = cena
            .objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Pilar { pilar: p2 })
            .expect("P2 na cena");
        assert!(obj_p2.malha.triangulos.len() >= 24 * 4);
        let obj_v1 = cena
            .objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Viga { viga: v1 })
            .expect("V1 na cena");
        assert!((obj_v1.caixa.min[2] - 2700.0).abs() < 1e-6);
        assert!((obj_v1.caixa.max[2] - 3100.0).abs() < 1e-6);
        let obj_l1 = cena
            .objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Laje { laje: l1 })
            .expect("L1 na cena");
        assert!(!obj_l1.malha.triangulos.is_empty());
        assert!((obj_l1.caixa.min[2] - 2950.0).abs() < 1e-6);
        assert!((obj_l1.caixa.max[2] - 3100.0).abs() < 1e-6);
    }

    #[test]
    fn parede_aplica_material_distinto_por_face_no_realista_e_na_maquete() {
        let mut projeto = Projeto::novo("parede-3d");
        let (parede_id, mat_esq, mat_dir, rec_esq, rec_dir) = projeto
            .transacao("parede com dois materiais", |tx| {
                let ambiente = tx.inserir(Ambiente {
                    codigo: 1,
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 1,
                    nivel: None,
                    etiquetas: vec![],
                });
                let rec_esq = tx.inserir(Recurso {
                    hash: "esq".into(),
                    extensao: "jpg".into(),
                    nome_original: "esq.jpg".into(),
                });
                let rec_dir = tx.inserir(Recurso {
                    hash: "dir".into(),
                    extensao: "jpg".into(),
                    nome_original: "dir.jpg".into(),
                });
                let mat_esq = tx.inserir(Material {
                    codigo: "PAR-ESQ".into(),
                    nome: "Tijolo Esquerda".into(),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: TipoMaterial::Outro,
                    cor: Some([180, 70, 50]),
                    textura: Some(rec_esq),
                    aparencia: None,
                });
                let mat_dir = tx.inserir(Material {
                    codigo: "PAR-DIR".into(),
                    nome: "Cimento Direita".into(),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: TipoMaterial::Outro,
                    cor: Some([60, 120, 190]),
                    textura: Some(rec_dir),
                    aparencia: None,
                });
                let parede_id = tx.inserir(modelo::Parede {
                    ambiente,
                    nivel: None,
                    inicio: modelo::PontoPlanta { x: 0.0, y: 0.0 },
                    fim: modelo::PontoPlanta { x: 3000.0, y: 0.0 },
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: modelo::LadoReferencia::Esquerdo,
                    fase: modelo::Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
                Ok((parede_id, mat_esq, mat_dir, rec_esq, rec_dir))
            })
            .unwrap()
            .0;

        // Mesmo sem material aplicado, a parede entra na cena 3D com aparência padrão para ser selecionável.
        let cena_sem = CenaVista::montar(&projeto, &CenasImportadas::new());
        let obj_sem = cena_sem
            .objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Parede { parede: parede_id })
            .expect("parede sem material deve aparecer selecionável na cena 3D");
        assert!(obj_sem.malha.cores.iter().all(|&c| c == COR_PADRAO_PAREDE));

        // Com materiais distintos nas duas faces: Realista (aparencias + texturas) e Maquete (cores).
        projeto
            .transacao("aplica faces", |tx| {
                tx.alterar(parede_id, |pa| {
                    pa.material_face_esquerda = Some(mat_esq);
                    pa.material_face_direita = Some(mat_dir);
                })
                .map(drop)
            })
            .unwrap();

        let mut imagens = ImagensDoCatalogo::new();
        imagens.insert(rec_esq, Arc::from(JPEG));
        imagens.insert(rec_dir, Arc::from([0xFFu8, 0xD8, 0xFF, 0xDB, 0x01, 0x02]));
        let cena = CenaVista::montar_com_imagens(&projeto, &CenasImportadas::new(), &imagens);
        let obj = cena
            .objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Parede { parede: parede_id })
            .expect("parede deve aparecer na cena");
        assert_eq!(obj.malha.triangulos.len(), 12);

        // Maquete: cores distintas por face (triângulos 4..6 = direita, 6..8 = esquerda, 0..4 = bordas).
        assert_eq!(obj.malha.cores[4], [60, 120, 190, 255]);
        assert_eq!(obj.malha.cores[5], [60, 120, 190, 255]);
        assert_eq!(obj.malha.cores[6], [180, 70, 50, 255]);
        assert_eq!(obj.malha.cores[7], [180, 70, 50, 255]);
        assert_eq!(obj.malha.cores[0], COR_PADRAO_PAREDE);

        // Realista: aparências distintas com suas respectivas texturas.
        let ap_dir = cena.aparencia(obj.malha.aparencia_do_triangulo(4)).unwrap();
        let ap_esq = cena.aparencia(obj.malha.aparencia_do_triangulo(6)).unwrap();
        let ap_borda = cena.aparencia(obj.malha.aparencia_do_triangulo(0)).unwrap();
        assert_eq!(ap_dir.cor_base, [60, 120, 190, 255]);
        assert_eq!(ap_esq.cor_base, [180, 70, 50, 255]);
        assert!(ap_dir.textura_cor.is_some());
        assert!(ap_esq.textura_cor.is_some());
        assert_ne!(ap_dir.textura_cor, ap_esq.textura_cor);
        assert_eq!(ap_borda.textura_cor, None);

        // Maquete também atribui um grupo próprio válido para a parede.
        let grupos = crate::maquete::grupos_da_cena(&cena);
        assert_ne!(grupos[obj.id as usize], 0);
    }

    #[test]
    fn bancada_aplica_material_acima_do_movel_no_realista_e_na_maquete() {
        let mut projeto = Projeto::novo("bancada-3d");
        let (movel_id, rec_pedra) = projeto
            .transacao("balcão com bancada", |tx| {
                let ambiente = tx.inserir(Ambiente {
                    codigo: 1,
                    nome: "Cozinha".into(),
                    pe_direito: 2700.0,
                    ordem: 1,
                    nivel: None,
                    etiquetas: vec![],
                });
                let rec_pedra = tx.inserir(Recurso {
                    hash: "pedra".into(),
                    extensao: "jpg".into(),
                    nome_original: "pedra.jpg".into(),
                });
                let mdf = tx.inserir(Material {
                    codigo: "MDF-18".into(),
                    nome: "MDF Branco".into(),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: TipoMaterial::Chapa {
                        espessura: Medida::de_mm(18.0).unwrap(),
                        comprimento: Medida::de_mm(2750.0).unwrap(),
                        largura: Medida::de_mm(1850.0).unwrap(),
                        tem_veio: false,
                        refilo: Medida::ZERO,
                    },
                    cor: Some([240, 240, 235]),
                    textura: None,
                    aparencia: None,
                });
                let pedra = tx.inserir(Material {
                    codigo: "PEDRA".into(),
                    nome: "Granito Preto".into(),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: TipoMaterial::Outro,
                    cor: Some([35, 38, 42]),
                    textura: Some(rec_pedra),
                    aparencia: None,
                });
                let movel_id = tx.inserir(Movel {
                    ambiente,
                    nome: "Balcão Pia".into(),
                    posicao: Transformacao::identidade(),
                    encostado_em: None,
                    receita: None,
                    ajustes: vec![],
                    numero: 0,
                    proximo_numero_peca: 1,
                    bancada: Some(modelo::BancadaVisual {
                        material: pedra,
                        espessura_mm: 40.0,
                        avanco_frontal_mm: 20.0,
                    }),
                    etiquetas: vec![],
                });
                tx.inserir(Chapa {
                    numero: 0,
                    movel: movel_id,
                    nome: Some("Lateral".into()),
                    origem: modelo::Origem::Manual,
                    papel: modelo::Papel::Outro("Lateral".into()),
                    material: mdf,
                    comprimento: Medida::de_mm(800.0).unwrap(),
                    largura: Medida::de_mm(550.0).unwrap(),
                    espessura: Medida::de_mm(18.0).unwrap(),
                    posicao: Transformacao::identidade(),
                    fitas: modelo::Fitas::default(),
                    veio: Veio::Indiferente,
                    usinagens: vec![],
                    etiquetas: vec![],
                });
                Ok((movel_id, rec_pedra))
            })
            .unwrap()
            .0;

        let mut imagens = ImagensDoCatalogo::new();
        imagens.insert(rec_pedra, Arc::from(JPEG));
        let cena = CenaVista::montar_com_imagens(&projeto, &CenasImportadas::new(), &imagens);
        let obj_chapa = cena
            .objetos
            .iter()
            .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { movel, .. } if movel == movel_id))
            .expect("chapa do móvel");
        let obj = cena
            .objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Bancada { movel: movel_id })
            .expect("bancada deve aparecer na cena");
        let caixa = obj.malha.caixa();
        // A chapa tem espessura 18 mm (Z de 0 a 18), então a bancada de 40 mm vai de Z=18 a Z=58.
        assert!(
            (caixa.min[2] - 18.0).abs() < 1e-3,
            "min Z = {}",
            caixa.min[2]
        );
        assert!(
            (caixa.max[2] - 58.0).abs() < 1e-3,
            "max Z = {}",
            caixa.max[2]
        );

        // Maquete: cor da pedra em todos os triângulos.
        assert!(obj.malha.cores.iter().all(|&c| c == [35, 38, 42, 255]));
        // Realista: aparência da pedra com textura.
        let ap = cena.aparencia(obj.malha.aparencia_do_triangulo(0)).unwrap();
        assert_eq!(ap.cor_base, [35, 38, 42, 255]);
        assert!(ap.textura_cor.is_some());

        // Maquete agrupa a bancada no mesmo grupo do móvel.
        let grupos = crate::maquete::grupos_da_cena(&cena);
        assert_ne!(grupos[obj.id as usize], 0);
        assert_eq!(grupos[obj.id as usize], grupos[obj_chapa.id as usize]);
    }

    #[test]
    fn bancada_de_movel_em_l_tem_uma_placa_por_trecho_e_nao_cobre_o_vazio() {
        let mut projeto = Projeto::novo("bancada-l");
        let movel_id = projeto
            .transacao("balcão em L com bancada", |tx| {
                let ambiente = tx.inserir(modelo::Ambiente {
                    codigo: 1,
                    nome: "Cozinha".into(),
                    pe_direito: 2700.0,
                    ordem: 1,
                    nivel: None,
                    etiquetas: vec![],
                });
                let mdf = tx.inserir(Material {
                    codigo: "MDF-18".into(),
                    nome: "MDF Branco".into(),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: TipoMaterial::Chapa {
                        espessura: Medida::de_mm(18.0).unwrap(),
                        comprimento: Medida::de_mm(2750.0).unwrap(),
                        largura: Medida::de_mm(1850.0).unwrap(),
                        tem_veio: false,
                        refilo: Medida::ZERO,
                    },
                    cor: Some([240, 240, 235]),
                    textura: None,
                    aparencia: None,
                });
                let pedra = tx.inserir(Material {
                    codigo: "PEDRA".into(),
                    nome: "Granito Preto".into(),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: TipoMaterial::Outro,
                    cor: Some([35, 38, 42]),
                    textura: None,
                    aparencia: None,
                });
                let movel_id = tx.inserir(Movel {
                    ambiente,
                    nome: "Balcão em L".into(),
                    posicao: Transformacao::identidade(),
                    encostado_em: None,
                    receita: Some(receita_de_l_para_a_bancada(mdf)),
                    ajustes: vec![],
                    numero: 0,
                    proximo_numero_peca: 3,
                    bancada: Some(modelo::BancadaVisual {
                        material: pedra,
                        espessura_mm: 40.0,
                        avanco_frontal_mm: 20.0,
                    }),
                    etiquetas: vec![],
                });
                // Braço A: x 0..1000, y 0..550. Braço B (trecho 1): x 0..550, y 550..1550.
                // O vazio interno do L é x 550..1000, y 550..1550.
                for (trecho, comprimento, largura, x, y) in [
                    (0u8, 1000.0, 550.0, 0.0, 0.0),
                    (1u8, 550.0, 1000.0, 0.0, 550.0),
                ] {
                    tx.inserir(Chapa {
                        numero: u32::from(trecho) + 1,
                        movel: movel_id,
                        nome: Some(format!("Lateral {}", trecho)),
                        origem: modelo::Origem::Gerada {
                            chave: modelo::Chave {
                                trecho,
                                no: 1,
                                papel: modelo::Papel::Outro("Lateral".into()),
                                indice: 0,
                            },
                        },
                        papel: modelo::Papel::Outro("Lateral".into()),
                        material: mdf,
                        comprimento: Medida::de_mm(comprimento).unwrap(),
                        largura: Medida::de_mm(largura).unwrap(),
                        espessura: Medida::de_mm(18.0).unwrap(),
                        posicao: Transformacao::translacao(x, y, 0.0),
                        fitas: modelo::Fitas::default(),
                        veio: Veio::Indiferente,
                        usinagens: vec![],
                        etiquetas: vec![],
                    });
                }
                Ok(movel_id)
            })
            .unwrap()
            .0;

        let cena = CenaVista::montar_com_imagens(
            &projeto,
            &CenasImportadas::new(),
            &ImagensDoCatalogo::new(),
        );
        let bancadas: Vec<&ObjetoVista> = cena
            .objetos
            .iter()
            .filter(|o| o.referencia == ReferenciaObjeto::Bancada { movel: movel_id })
            .collect();
        assert_eq!(bancadas.len(), 2, "uma placa por trecho do L");
        let cobre = |b: &ObjetoVista, x: f64, y: f64| {
            let c = b.malha.caixa();
            x >= c.min[0] && x <= c.max[0] && y >= c.min[1] && y <= c.max[1]
        };
        assert!(
            !bancadas.iter().any(|b| cobre(b, 800.0, 1000.0)),
            "o vazio interno do L não pode ficar coberto pela bancada"
        );
        assert!(
            bancadas.iter().any(|b| cobre(b, 800.0, 300.0)),
            "o braço A precisa de placa"
        );
        assert!(
            bancadas.iter().any(|b| cobre(b, 300.0, 1000.0)),
            "o braço B precisa de placa"
        );
    }

    /// Receita de um L de dois trechos (A passa, B para no canto aberto), só para o móvel ser
    /// válido na transação: as chapas de teste são postas à mão.
    fn receita_de_l_para_a_bancada(material: Id<Material>) -> modelo::Receita {
        let trecho = |no: u32, largura: f64| modelo::Trecho {
            caixa: modelo::Caixa {
                largura: Medida::de_mm(largura).unwrap(),
                altura: Medida::de_mm(720.0).unwrap(),
                profundidade: Medida::de_mm(560.0).unwrap(),
                material_caixa: material,
                material_fundo: material,
                material_frente: material,
                material_fita_caixa: None,
                material_fita_frente: None,
                tampo: modelo::Tampo::Inteiro,
                base: modelo::Base::Chao,
                lateral_a_vista: [false, false],
            },
            interior: modelo::Vao {
                no,
                conteudo: modelo::Conteudo::Livre(vec![]),
            },
            frentes: vec![],
            acabamentos: modelo::Acabamentos::default(),
        };
        modelo::Receita {
            motor: 1,
            trechos: vec![trecho(10, 1000.0), trecho(20, 1000.0)],
            cantos: vec![modelo::Canto {
                virada: modelo::Lado::Direita,
                passa: modelo::Passa::Primeiro,
                tipo: modelo::TipoDeCanto::Aberto,
                regua: Medida::ZERO,
            }],
            padrao: modelo::PadraoConstrutivo::default(),
            proximo_no: 100,
        }
    }
}

#[cfg(test)]
mod testes_estrutura_na_planta {
    use super::*;
    use modelo::{Fase, Nivel, PerfilPilar};

    /// Os vértices do objeto no plano `(x, y)`.
    fn xy_da_malha(o: &ObjetoVista) -> Vec<[f64; 2]> {
        (0..o.malha.triangulos.len())
            .flat_map(|ti| o.malha.vertices_do_triangulo(ti))
            .map(|v| [v[0], v[1]])
            .collect()
    }

    /// Os cantos do 3D e os da planta são os mesmos, com 1 mm de tolerância nos dois sentidos.
    fn confere_cantos(xy: &[[f64; 2]], cantos: &[PontoPlanta]) {
        let perto = |a: [f64; 2], b: PontoPlanta| (a[0] - b.x).hypot(a[1] - b.y) < 1.0;
        for c in cantos {
            assert!(
                xy.iter().any(|p| perto(*p, *c)),
                "falta o canto {c:?} no 3D"
            );
        }
        for p in xy {
            assert!(
                cantos.iter().any(|c| perto(*p, *c)),
                "vértice {p:?} fora da planta"
            );
        }
    }

    fn projeto_com_nivel() -> (Projeto, Id<Nivel>) {
        let mut projeto = Projeto::novo("Teste");
        let (nivel, _) = projeto
            .transacao("Nível", |tx| {
                Ok(tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2800.0,
                    ordem: 0,
                    etiquetas: vec![],
                }))
            })
            .expect("nível");
        (projeto, nivel)
    }

    fn viga(nivel: Id<Nivel>, inicio: (f64, f64), fim: (f64, f64)) -> Viga {
        Viga {
            nome: "Viga".into(),
            nivel,
            ambiente: None,
            material: None,
            inicio: PontoPlanta::novo(inicio.0, inicio.1),
            fim: PontoPlanta::novo(fim.0, fim.1),
            largura: 200.0,
            altura: 400.0,
            elevacao_base: 0.0,
            fase: Fase::Existente,
            etiquetas: vec![],
        }
    }

    fn pilar(nivel: Id<Nivel>, centro: (f64, f64), angulo_graus: f64) -> Pilar {
        Pilar {
            nome: "Pilar".into(),
            nivel,
            ambiente: None,
            material: None,
            perfil: PerfilPilar::Retangular {
                centro: PontoPlanta::novo(centro.0, centro.1),
                largura: 200.0,
                profundidade: 800.0,
                angulo_graus,
            },
            elevacao_base: 0.0,
            altura: 2800.0,
            fase: Fase::Existente,
            etiquetas: vec![],
        }
    }

    fn cena_com_viga(v: &Viga) -> CenaVista {
        let (mut projeto, _) = projeto_com_nivel();
        let v = Viga {
            nivel: projeto
                .niveis()
                .iter()
                .next()
                .map(|(id, _)| id)
                .expect("nível"),
            ..v.clone()
        };
        projeto
            .transacao("Viga", |tx| {
                tx.inserir(v);
                Ok(())
            })
            .expect("viga");
        CenaVista::montar(&projeto, &CenasImportadas::new())
    }

    fn objeto_da_viga(cena: &CenaVista) -> &ObjetoVista {
        cena.objetos
            .iter()
            .find(|o| matches!(o.referencia, ReferenciaObjeto::Viga { .. }))
            .expect("viga na cena")
    }

    #[test]
    fn viga_em_y_tem_os_cantos_da_planta() {
        let v = viga(Id::novo(), (0.0, 0.0), (0.0, 4000.0));
        let cena = cena_com_viga(&v);
        confere_cantos(
            &xy_da_malha(objeto_da_viga(&cena)),
            &v.cantos_planta().expect("viga com comprimento"),
        );
    }

    #[test]
    fn viga_na_diagonal_tem_os_cantos_da_planta() {
        let v = viga(Id::novo(), (1000.0, -500.0), (4000.0, 3500.0));
        let cena = cena_com_viga(&v);
        confere_cantos(
            &xy_da_malha(objeto_da_viga(&cena)),
            &v.cantos_planta().expect("viga com comprimento"),
        );
    }

    fn cena_com_pilar(p: &Pilar) -> CenaVista {
        let (mut projeto, _) = projeto_com_nivel();
        let p = Pilar {
            nivel: projeto
                .niveis()
                .iter()
                .next()
                .map(|(id, _)| id)
                .expect("nível"),
            ..p.clone()
        };
        projeto
            .transacao("Pilar", |tx| {
                tx.inserir(p);
                Ok(())
            })
            .expect("pilar");
        CenaVista::montar(&projeto, &CenasImportadas::new())
    }

    fn confere_pilar(angulo_graus: f64) {
        let p = pilar(Id::novo(), (1000.0, 2000.0), angulo_graus);
        let cena = cena_com_pilar(&p);
        let o = cena
            .objetos
            .iter()
            .find(|o| matches!(o.referencia, ReferenciaObjeto::Pilar { .. }))
            .expect("pilar na cena");
        confere_cantos(
            &xy_da_malha(o),
            &p.cantos_retangulo().expect("pilar retangular"),
        );
    }

    #[test]
    fn pilar_a_45_graus_tem_os_cantos_da_planta() {
        confere_pilar(45.0);
    }

    #[test]
    fn pilar_a_90_graus_tem_os_cantos_da_planta() {
        confere_pilar(90.0);
    }
}

#[cfg(test)]
mod testes_movel_em_nivel_elevado {
    use super::*;
    use modelo::{
        Ambiente, BancadaVisual, Fitas, Medida, Movel, Nivel, Origem, Papel, TipoMaterial, Veio,
    };

    /// Um móvel com chapa e bancada, num ambiente do nível `elevacao_da_sala` (e um térreo no zero).
    fn projeto_com_movel(elevacao_da_sala: f64) -> Projeto {
        let mm = |v: i32| Medida::de_decimos(v * 10);
        let mut projeto = Projeto::novo("Teste");
        projeto
            .transacao("Montar", |tx| {
                let material = tx.inserir(Material {
                    nome: "MDF".into(),
                    codigo: "MDF".into(),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: TipoMaterial::Chapa {
                        espessura: mm(18),
                        comprimento: mm(2750),
                        largura: mm(1850),
                        tem_veio: false,
                        refilo: mm(0),
                    },
                    cor: Some([200, 160, 110]),
                    textura: None,
                    aparencia: None,
                });
                tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2800.0,
                    ordem: 0,
                    etiquetas: vec![],
                });
                let nivel_da_sala = tx.inserir(Nivel {
                    nome: "Piso 1".into(),
                    elevacao: elevacao_da_sala,
                    pe_direito: 2700.0,
                    ordem: 1,
                    etiquetas: vec![],
                });
                let ambiente = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel_da_sala),
                    etiquetas: vec![],
                });
                let movel = tx.inserir(Movel {
                    proximo_numero_peca: 1,
                    ambiente,
                    nome: "Balcão".into(),
                    posicao: Transformacao::identidade(),
                    receita: None,
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    bancada: Some(BancadaVisual {
                        material,
                        espessura_mm: 40.0,
                        avanco_frontal_mm: 0.0,
                    }),
                });
                tx.inserir(Chapa {
                    numero: 0,
                    movel,
                    nome: None,
                    origem: Origem::Manual,
                    papel: Papel::Outro("Teste".into()),
                    comprimento: mm(800),
                    largura: mm(500),
                    espessura: mm(18),
                    material,
                    veio: Veio::Indiferente,
                    fitas: Fitas::default(),
                    usinagens: vec![],
                    posicao: Transformacao::identidade(),
                    etiquetas: vec![],
                });
                Ok(())
            })
            .expect("montar");
        projeto
    }

    /// A cena de um móvel com chapa, bancada, ferragem (caixa) e ferragem desenhada, como a
    /// janela da obra monta.
    fn cena_do_movel(elevacao_da_sala: f64) -> CenaVista {
        let projeto = projeto_com_movel(elevacao_da_sala);
        let movel = projeto
            .moveis()
            .iter()
            .next()
            .map(|(id, _)| id)
            .expect("móvel");
        let mut cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        cena.acrescentar_ferragens(
            &projeto,
            &[FerragemNaCena {
                movel,
                no: 1,
                local: Transformacao::translacao(100.0, 50.0, 20.0),
                tamanho: [30.0, 20.0, 40.0],
            }],
        );
        cena.acrescentar_ferragens_desenhadas(
            &projeto,
            &[FerragemDesenhadaNaCena {
                movel,
                ferragem: Id::novo(),
                portadora: None,
                nome: "Puxador".into(),
                triangulos: vec![[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]]],
            }],
        );
        cena
    }

    fn objeto_de(cena: &CenaVista, nome: &str) -> Caixa3 {
        let achados: Vec<&ObjetoVista> = cena.objetos.iter().filter(|o| o.nome == nome).collect();
        assert_eq!(achados.len(), 1, "um objeto chamado {nome:?}");
        achados[0].caixa
    }

    #[test]
    fn base_da_chapa_no_nivel_elevado_fica_na_cota_do_piso() {
        let cena = cena_do_movel(2800.0);
        let chapa = cena
            .objetos
            .iter()
            .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { .. }))
            .expect("chapa na cena");
        assert!(
            (chapa.caixa.min[2] - 2800.0).abs() < 1e-6,
            "{:?}",
            chapa.caixa
        );
    }

    #[test]
    fn cada_peca_do_movel_sobe_a_cota_do_piso_e_nao_muda_em_planta() {
        let terreo = cena_do_movel(0.0);
        let elevado = cena_do_movel(2800.0);
        assert_eq!(terreo.objetos.len(), elevado.objetos.len());
        let nomes: Vec<&str> = terreo.objetos.iter().map(|o| o.nome.as_str()).collect();
        for nome in &nomes {
            let a = objeto_de(&terreo, nome);
            let b = objeto_de(&elevado, nome);
            for k in 0..2 {
                assert!((a.min[k] - b.min[k]).abs() < 1e-6, "{nome}: min[{k}]");
                assert!((a.max[k] - b.max[k]).abs() < 1e-6, "{nome}: max[{k}]");
            }
            assert!(
                (b.min[2] - a.min[2] - 2800.0).abs() < 1e-6,
                "{nome}: base {b:?}"
            );
            assert!(
                (b.max[2] - a.max[2] - 2800.0).abs() < 1e-6,
                "{nome}: topo {b:?}"
            );
        }
        // Chapa, bancada, ferragem e ferragem desenhada: as quatro peças estão lá.
        let refs: Vec<&ReferenciaObjeto> = terreo.objetos.iter().map(|o| &o.referencia).collect();
        assert!(
            refs.iter()
                .any(|r| matches!(r, ReferenciaObjeto::Chapa { .. }))
        );
        assert!(
            refs.iter()
                .any(|r| matches!(r, ReferenciaObjeto::Bancada { .. }))
        );
        assert!(
            refs.iter()
                .any(|r| matches!(r, ReferenciaObjeto::Ferragem { .. }))
        );
        assert!(
            refs.iter()
                .any(|r| matches!(r, ReferenciaObjeto::FerragemDesenhada { .. }))
        );
    }
}

#[cfg(test)]
mod testes_cor_na_cena {
    use super::*;

    /// Uma imagem PNG de `l x a` pixels com a cor de cada um dada por `cor(x, y)`.
    fn png(l: u32, a: u32, cor: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let mut img = image::RgbaImage::new(l, a);
        for (x, y, p) in img.enumerate_pixels_mut() {
            let c = cor(x, y);
            *p = image::Rgba([c[0], c[1], c[2], 255]);
        }
        let mut bytes = std::io::Cursor::new(Vec::new());
        img.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    /// Um material sem cor cadastrada, com a foto `recurso` (se houver) e o nome dado.
    fn material(nome: &str, cor: Option<[u8; 3]>, recurso: Option<Id<Recurso>>) -> Material {
        Material {
            nome: nome.into(),
            codigo: "M".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Outro,
            cor,
            textura: recurso,
            aparencia: None,
        }
    }

    /// Os bytes de uma foto no catálogo, para o recurso dado.
    fn catalogo(recurso: Id<Recurso>, bytes: Vec<u8>) -> ImagensDoCatalogo {
        let mut imagens = ImagensDoCatalogo::new();
        imagens.insert(recurso, Arc::from(bytes));
        imagens
    }

    #[test]
    fn a_cor_cadastrada_vence_a_foto() {
        let recurso = Id::novo();
        let m = material("Mármore", Some([60, 120, 190]), Some(recurso));
        let imagens = catalogo(recurso, png(4, 4, |_, _| [240, 240, 240]));
        let cor = cor_na_cena(Some(&m), &imagens, &mut ChavesDasTexturas::new());
        assert_eq!(cor, [60, 120, 190, 255]);
    }

    #[test]
    fn mármore_claro_da_a_cor_da_foto_e_nao_a_do_nome() {
        let recurso = Id::novo();
        let m = material("Mármore", None, Some(recurso));
        let imagens = catalogo(recurso, png(4, 4, |_, _| [200, 200, 200]));
        let cor = cor_na_cena(Some(&m), &imagens, &mut ChavesDasTexturas::new());
        // A média em luz linear de um cinza de 200 volta para 200 (± 1 de arredondamento).
        for c in &cor[..3] {
            assert!((i32::from(*c) - 200).abs() <= 1, "cor {cor:?}");
        }
        assert_eq!(cor[3], 255);
        // O nome "Mármore" daria um tom quente de pedra, não cinza.
        assert_ne!(cor, cor_do_material(Some(&material("Mármore", None, None))));
    }

    #[test]
    fn xadrez_preto_e_branco_da_188_e_nao_128() {
        // A média em luz linear de preto e branco é 0,5 linear, que em sRGB é 188 (a média dos bytes daria 128).
        let recurso = Id::novo();
        let m = material("Xadrez", None, Some(recurso));
        let imagens = catalogo(
            recurso,
            png(2, 2, |x, y| {
                if (x + y) % 2 == 0 {
                    [0, 0, 0]
                } else {
                    [255, 255, 255]
                }
            }),
        );
        let cor = cor_na_cena(Some(&m), &imagens, &mut ChavesDasTexturas::new());
        assert_eq!(cor, [188, 188, 188, 255]);
    }

    #[test]
    fn foto_ilegivel_e_foto_ausente_caem_na_cor_do_nome() {
        let recurso = Id::novo();
        let m = material("Mármore", None, Some(recurso));
        let de_nome = cor_do_material(Some(&m));
        let ruim = catalogo(recurso, b"lixo".to_vec());
        assert_eq!(
            cor_na_cena(Some(&m), &ruim, &mut ChavesDasTexturas::new()),
            de_nome
        );
        let ausente = ImagensDoCatalogo::new();
        assert_eq!(
            cor_na_cena(Some(&m), &ausente, &mut ChavesDasTexturas::new()),
            de_nome
        );
    }

    #[test]
    fn sem_material_e_a_cor_padrao_da_chapa() {
        let imagens = ImagensDoCatalogo::new();
        assert_eq!(
            cor_na_cena(None, &imagens, &mut ChavesDasTexturas::new()),
            COR_PADRAO_CHAPA
        );
    }

    /// A foto de teste é cinza 200: a média em luz linear volta para 200 (±1).
    const FOTO: [u8; 3] = [200, 200, 200];

    /// Cada canal de `cor` a até 1 de `esperada`, e alfa 255.
    fn perto(cor: [u8; 4], esperada: [u8; 3]) -> bool {
        cor[3] == 255 && (0..3).all(|i| (i32::from(cor[i]) - i32::from(esperada[i])).abs() <= 1)
    }

    /// Um projeto com um nível de piso (cota 0), um ambiente nele, a foto `recurso` no projeto e o
    /// material "Mármore" sem cor, com essa foto. Devolve o projeto, o material, a foto, o ambiente e
    /// o nível.
    fn projeto_com() -> (
        Projeto,
        Id<Material>,
        Id<Recurso>,
        Id<modelo::Ambiente>,
        Id<modelo::Nivel>,
    ) {
        let mut p = Projeto::novo("cor da foto");
        let ((mat, recurso, ambiente, nivel), _) = p
            .transacao("Montar", |tx| {
                let recurso = tx.inserir(modelo::Recurso {
                    hash: "ab".repeat(32),
                    extensao: "png".into(),
                    nome_original: "marmore.png".into(),
                });
                let nivel = tx.inserir(modelo::Nivel {
                    nome: "Piso".into(),
                    elevacao: 0.0,
                    pe_direito: 2800.0,
                    ordem: 0,
                    etiquetas: vec![],
                });
                // Do tipo chapa: a chapa e a bancada só aceitam material de chapa.
                let mat = tx.inserir(modelo::Material {
                    nome: "Mármore".into(),
                    codigo: "M".into(),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: modelo::TipoMaterial::Chapa {
                        espessura: modelo::Medida::de_decimos(180),
                        comprimento: modelo::Medida::de_decimos(27500),
                        largura: modelo::Medida::de_decimos(18500),
                        tem_veio: false,
                        refilo: modelo::Medida::ZERO,
                    },
                    cor: None,
                    textura: Some(recurso),
                    aparencia: None,
                });
                let ambiente = tx.inserir(modelo::Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2800.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                    codigo: 1,
                });
                Ok((mat, recurso, ambiente, nivel))
            })
            .expect("montar");
        (p, mat, recurso, ambiente, nivel)
    }

    /// Um móvel "Balcão" no `ambiente`, com uma chapa de 800 x 500 x 18 mm do material `mat`. Com
    /// `bancada`, a bancada de 40 mm do mesmo material (como em `projeto_com_movel`).
    fn com_movel(
        p: &mut Projeto,
        ambiente: Id<modelo::Ambiente>,
        mat: Id<Material>,
        bancada: bool,
    ) -> (Id<modelo::Movel>, Id<modelo::Chapa>) {
        let mm = |v: i32| modelo::Medida::de_decimos(v * 10);
        let ((movel, chapa), _) = p
            .transacao("móvel", |tx| {
                let movel = tx.inserir(modelo::Movel {
                    ambiente,
                    nome: "Balcão".into(),
                    posicao: modelo::Transformacao::identidade(),
                    receita: None,
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    proximo_numero_peca: 0,
                    bancada: bancada.then_some(modelo::BancadaVisual {
                        material: mat,
                        espessura_mm: 40.0,
                        avanco_frontal_mm: 0.0,
                    }),
                });
                let chapa = tx.inserir(modelo::Chapa {
                    movel,
                    nome: None,
                    origem: modelo::Origem::Manual,
                    papel: modelo::Papel::Outro("Teste".into()),
                    comprimento: mm(800),
                    largura: mm(500),
                    espessura: mm(18),
                    material: mat,
                    veio: modelo::Veio::Indiferente,
                    fitas: modelo::Fitas::default(),
                    usinagens: vec![],
                    posicao: modelo::Transformacao::identidade(),
                    etiquetas: vec![],
                    numero: 0,
                });
                Ok((movel, chapa))
            })
            .expect("móvel");
        (movel, chapa)
    }

    /// Monta a cena de `p` com as imagens e os modelos livres dados.
    fn montar(
        p: &Projeto,
        imagens: &ImagensDoCatalogo,
        modelos: &MalhasDoModeloLivre,
    ) -> CenaVista {
        CenaVista::montar_com_cache(
            p,
            &CenasImportadas::new(),
            imagens,
            modelos,
            &mut ChavesDasTexturas::new(),
        )
    }

    /// Confere o objeto `refer` da cena. Com a foto do material `recurso`, cada triângulo (fora
    /// `ignora`) e a aparência dele estão na cor da foto. Sem a foto, a cor é a do nome do material.
    fn confere_objeto(
        p: &Projeto,
        mat: Id<Material>,
        recurso: Id<Recurso>,
        modelos: &MalhasDoModeloLivre,
        refer: ReferenciaObjeto,
        ignora: &[[u8; 4]],
    ) {
        let nome = cor_do_material(p.obter(mat));
        let mut imagens = ImagensDoCatalogo::new();
        imagens.insert(recurso, Arc::from(png(4, 4, |_, _| FOTO)));
        let com = montar(p, &imagens, modelos);
        let objeto = com
            .objetos
            .iter()
            .find(|o| o.referencia == refer)
            .expect("objeto na cena");
        let mut conferidos = 0;
        for (i, cor) in objeto.malha.cores.iter().enumerate() {
            if ignora.contains(cor) {
                continue;
            }
            assert!(perto(*cor, FOTO), "triângulo {i} com {cor:?}");
            let ap = com
                .aparencia(objeto.malha.aparencias[i])
                .expect("aparência do triângulo");
            assert!(perto(ap.cor_base, FOTO), "aparência {:?}", ap.cor_base);
            conferidos += 1;
        }
        assert!(conferidos > 0, "nenhum triângulo conferido");

        let sem = montar(p, &ImagensDoCatalogo::new(), modelos);
        let objeto = sem
            .objetos
            .iter()
            .find(|o| o.referencia == refer)
            .expect("objeto na cena sem foto");
        for (i, cor) in objeto.malha.cores.iter().enumerate() {
            if ignora.contains(cor) {
                continue;
            }
            assert_eq!(*cor, nome, "triângulo {i} sem a foto");
        }
    }

    #[test]
    fn chapa_de_movel_com_material_sem_cor_mostra_a_cor_da_foto() {
        let (mut p, mat, recurso, ambiente, _) = projeto_com();
        let (movel, chapa) = com_movel(&mut p, ambiente, mat, false);
        confere_objeto(
            &p,
            mat,
            recurso,
            &MalhasDoModeloLivre::new(),
            ReferenciaObjeto::Chapa { chapa, movel },
            &[],
        );
    }

    #[test]
    fn bancada_com_material_sem_cor_mostra_a_cor_da_foto() {
        let (mut p, mat, recurso, ambiente, _) = projeto_com();
        let (movel, _) = com_movel(&mut p, ambiente, mat, true);
        confere_objeto(
            &p,
            mat,
            recurso,
            &MalhasDoModeloLivre::new(),
            ReferenciaObjeto::Bancada { movel },
            &[],
        );
    }

    #[test]
    fn face_de_parede_com_material_sem_cor_mostra_a_cor_da_foto() {
        let (mut p, mat, recurso, ambiente, _) = projeto_com();
        let (parede, _) = p
            .transacao("parede", |tx| {
                Ok(tx.inserir(modelo::Parede {
                    ambiente,
                    nivel: None,
                    inicio: modelo::PontoPlanta { x: 0.0, y: 0.0 },
                    fim: modelo::PontoPlanta { x: 3000.0, y: 0.0 },
                    espessura: 150.0,
                    altura: 2800.0,
                    lado_referencia: modelo::LadoReferencia::Esquerdo,
                    fase: modelo::Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: Some(mat),
                    material_face_direita: Some(mat),
                }))
            })
            .expect("parede");
        // O miolo da parede segue com a cor padrão; as duas faces, com o material, levam a foto.
        confere_objeto(
            &p,
            mat,
            recurso,
            &MalhasDoModeloLivre::new(),
            ReferenciaObjeto::Parede { parede },
            &[COR_PADRAO_PAREDE],
        );
    }

    #[test]
    fn pilar_com_material_sem_cor_mostra_a_cor_da_foto() {
        let (mut p, mat, recurso, _, nivel) = projeto_com();
        let (pilar, _) = p
            .transacao("pilar", |tx| {
                Ok(tx.inserir(modelo::Pilar {
                    nome: "Pilar".into(),
                    nivel,
                    ambiente: None,
                    material: Some(mat),
                    perfil: modelo::PerfilPilar::Retangular {
                        centro: modelo::PontoPlanta { x: 0.0, y: 0.0 },
                        largura: 200.0,
                        profundidade: 200.0,
                        angulo_graus: 0.0,
                    },
                    elevacao_base: 0.0,
                    altura: 2800.0,
                    fase: modelo::Fase::default(),
                    etiquetas: Vec::new(),
                }))
            })
            .expect("pilar");
        confere_objeto(
            &p,
            mat,
            recurso,
            &MalhasDoModeloLivre::new(),
            ReferenciaObjeto::Pilar { pilar },
            &[],
        );
    }

    #[test]
    fn face_pintada_de_modelo_livre_com_material_sem_cor_mostra_a_cor_da_foto() {
        let (mut p, mat, recurso, ambiente, _) = projeto_com();
        let (objeto, _) = p
            .transacao("modelo livre", |tx| {
                Ok(tx.inserir(modelo::ObjetoLivre {
                    ambiente,
                    nome: "Tampo".into(),
                    posicao: modelo::Transformacao::identidade(),
                    geometria: modelo::GeometriaLivre::vazia(),
                    etiquetas: Vec::new(),
                }))
            })
            .expect("objeto");
        // Um triângulo de 600 mm, pintado com o material do projeto (a reserva é madeira).
        let malha = MalhaDoModeloLivre {
            malha: MalhaMundo {
                posicoes: vec![[0.0, 0.0, 0.0], [600.0, 0.0, 0.0], [0.0, 600.0, 0.0]],
                triangulos: vec![[0, 1, 2]],
                cores: vec![[200, 100, 50, 255]],
                aparencias: vec![1],
                uvs: Vec::new(),
                arestas: vec![[0, 1]],
            },
            aparencias: vec![Aparencia::opaca("Madeira", [200, 100, 50], 0.5, 0.0)],
            do_projeto: vec![Some(mat)],
            soltas: Vec::new(),
        };
        let modelos = BTreeMap::from([(objeto, Arc::new(malha))]);
        confere_objeto(
            &p,
            mat,
            recurso,
            &modelos,
            ReferenciaObjeto::ModeloLivre { objeto },
            &[],
        );
    }

    /// Porta com material no detalhe (sem cor, com foto): a folha e o marco saem com a cor da foto. O
    /// vidro e o metal (ferragens) têm cor própria e ficam de fora da conta.
    #[test]
    fn esquadria_com_material_sem_cor_mostra_a_cor_da_foto() {
        let (mut p, mat, recurso, ambiente, _) = projeto_com();
        let abertura = p
            .transacao("porta", |tx| {
                let parede = tx.inserir(modelo::Parede {
                    ambiente,
                    nivel: None,
                    inicio: modelo::PontoPlanta { x: 0.0, y: 0.0 },
                    fim: modelo::PontoPlanta { x: 3000.0, y: 0.0 },
                    espessura: 150.0,
                    altura: 2800.0,
                    lado_referencia: modelo::LadoReferencia::Esquerdo,
                    fase: modelo::Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
                Ok(tx.inserir(modelo::Abertura {
                    parede,
                    tipo: modelo::TipoAbertura::Porta,
                    posicao: 500.0,
                    largura: 800.0,
                    altura: 2100.0,
                    peitoril: 0.0,
                    sentido: Some(modelo::SentidoAbertura {
                        dobradica: modelo::LadoPorta::Esquerda,
                        abre_para_referencia: true,
                    }),
                    detalhe: Some(modelo::DetalheDaEsquadria {
                        folha: modelo::TipoDeFolha::Giro,
                        folhas: 1,
                        material: Some(mat),
                        acabamento: String::new(),
                        codigo: None,
                    }),
                    fase: modelo::Fase::Existente,
                    etiquetas: vec![],
                }))
            })
            .expect("porta")
            .0;
        let metal = [COR_METAL[0], COR_METAL[1], COR_METAL[2], 255];
        confere_objeto(
            &p,
            mat,
            recurso,
            &MalhasDoModeloLivre::new(),
            ReferenciaObjeto::Abertura { abertura },
            &[[204, 226, 235, 255], metal],
        );
    }

    /// Materiais para o preparo: cor cadastrada, sem foto, foto ausente, foto ilegível, seis cinzas
    /// distintas e um material que repete a primeira cinza (mesmos bytes, outro material).
    /// Material e cinza da foto (`None` se o material não tem cinza de teste).
    type Achado = (Id<Material>, Option<u8>);

    fn projeto_de_fotos() -> (Projeto, Vec<Achado>, ImagensDoCatalogo) {
        let cinzas: [u8; 6] = [30, 80, 130, 180, 220, 250];
        let mut p = Projeto::novo("preparo");
        let (recursos, _) = p
            .transacao("fotos", |tx| {
                let mut r = Vec::new();
                for i in 0..8u8 {
                    r.push(tx.inserir(modelo::Recurso {
                        hash: format!("{i:02}").repeat(32),
                        extensao: "png".into(),
                        nome_original: format!("foto{i}.png"),
                    }));
                }
                Ok(r)
            })
            .expect("fotos");
        let mut imagens = ImagensDoCatalogo::new();
        for (i, &g) in cinzas.iter().enumerate() {
            imagens.insert(recursos[i], Arc::from(png(4, 4, |_, _| [g, g, g])));
        }
        // recursos[6] tem bytes que não são imagem; recursos[7] fica fora de `imagens`.
        imagens.insert(recursos[6], Arc::from(b"isto nao e uma imagem".to_vec()));
        let (ids, _) = p
            .transacao("materiais", |tx| {
                let sem_cinza = [
                    (
                        tx.inserir(material("Cadastrado", Some([10, 20, 30]), None)),
                        None,
                    ),
                    (tx.inserir(material("Sem foto", None, None)), None),
                    (
                        tx.inserir(material("Foto ausente", None, Some(recursos[7]))),
                        None,
                    ),
                    (
                        tx.inserir(material("Ilegivel", None, Some(recursos[6]))),
                        None,
                    ),
                    (
                        tx.inserir(material("Repete", None, Some(recursos[0]))),
                        None,
                    ),
                ];
                let mut ids: Vec<Achado> = sem_cinza.into_iter().collect();
                for (i, &g) in cinzas.iter().enumerate() {
                    ids.push((
                        tx.inserir(material("Cinza", None, Some(recursos[i]))),
                        Some(g),
                    ));
                }
                Ok(ids)
            })
            .expect("materiais");
        (p, ids, imagens)
    }

    /// O preparo pega uma foto por conteúdo: seis cinzas e a ilegível (sete), sem a cadastrada, a sem
    /// foto, a ausente e a repetida.
    #[test]
    fn texturas_sem_cor_sao_uma_por_conteudo_e_so_das_fotos_sem_cor() {
        let (p, _, imagens) = projeto_de_fotos();
        let texturas = texturas_sem_cor(&p, &imagens, &mut ChavesDasTexturas::new());
        assert_eq!(texturas.len(), 7, "seis cinzas e a ilegível");
    }

    /// O preparo não entra em pânico com foto ilegível ou ausente, e cada cinza sai com a sua cor (±1),
    /// como a montagem vai buscar depois.
    #[test]
    fn preparo_das_fotos_deixa_cada_cinza_com_a_sua_cor() {
        let (p, ids, imagens) = projeto_de_fotos();
        let mut chaves = ChavesDasTexturas::new();
        preparar_cores_das_fotos(&p, &imagens, &mut chaves);
        preparar_cores_das_fotos(&p, &ImagensDoCatalogo::new(), &mut ChavesDasTexturas::new());
        for (id, g) in ids {
            let m = p.obter(id).expect("material");
            let Some(g) = g else {
                continue;
            };
            let cor = cor_na_cena(Some(m), &imagens, &mut chaves);
            for canal in 0..3 {
                assert!(
                    (cor[canal] as i32 - g as i32).abs() <= 1,
                    "{} canal {canal}: {cor:?} contra cinza {g}",
                    m.nome
                );
            }
        }
    }
}
