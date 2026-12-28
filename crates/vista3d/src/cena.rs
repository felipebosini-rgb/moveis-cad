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
mod testes;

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
mod testes_texturas_de_decoracao;

#[cfg(test)]
mod testes_estrutura_na_planta;

#[cfg(test)]
mod testes_movel_em_nivel_elevado;

#[cfg(test)]
mod testes_cor_na_cena;
