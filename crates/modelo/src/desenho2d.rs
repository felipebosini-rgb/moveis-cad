//! Tipos de dados do documento do desenho 2D (o CAD 2D no estilo DXF).
//!
//! São dados puros com `serde`: nada aqui lê ou grava DXF, mede ou desenha. O pacote `cad2d`
//! reexporta estes tipos em `cad2d::documento` e acrescenta a lógica (leitura e gravação de
//! DXF, limites, ligações de cota). Eles ficam no `modelo` porque o [`Desenho2D`] do projeto
//! precisa do tipo e o `cad2d` depende do `modelo` (o contrário seria um ciclo).
//!
//! # Convenções
//!
//! - Medidas em `f64`, na unidade do desenho (`unidade`, o `$INSUNITS` do DXF; 4 = mm).
//!   Ângulos em graus, como no DXF.
//! - Toda entidade tem um [`Id`] próprio. O que no DXF é referência por handle (a ponta de uma
//!   cota ligada a uma entidade, o contorno que recorta uma janela) aqui é o `Id` da entidade.
//! - As coleções são `Vec` na ordem do arquivo: a ordem importa para regravar igual.
//! - Nomes de camada, tipo de linha, estilo e bloco não diferem maiúsculas de minúsculas
//!   ([`mesmo_nome`]); as buscas por nome do [`Documento2D`] seguem essa regra.
//! - Todos os campos de [`Documento2D`] têm valor padrão ao ler o JSON: `{}` é um documento
//!   novo (a conversão do formato 2 para o 3 usa isso).
//!
//! # JSON
//!
//! Segue a convenção do `modelo` (ver a documentação da raiz). A [`Forma2D`] vai no mesmo
//! objeto da entidade, com a etiqueta no campo `forma` (`{"id": "...", "comuns": {...},
//! "forma": "linha", "inicio": {...}}`).

use serde::{Deserialize, Serialize};

use crate::id::Id;
use crate::vista::DefinicaoDeVista;

/// Cor "por bloco" (ACI 0).
pub const COR_POR_BLOCO: i32 = 0;
/// Cor "por camada" (ACI 256).
pub const COR_POR_CAMADA: i32 = 256;
/// Espessura de linha (centésimos de mm, como o grupo 370 do DXF): a da camada.
pub const ESPESSURA_POR_CAMADA: i32 = -1;
/// Espessura de linha: a do bloco.
pub const ESPESSURA_POR_BLOCO: i32 = -2;
/// Espessura de linha: a padrão.
pub const ESPESSURA_PADRAO: i32 = -3;

/// Compara nomes de tabela do DXF sem diferença de maiúsculas e minúsculas.
pub fn mesmo_nome(a: &str, b: &str) -> bool {
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    if a.is_ascii() && b.is_ascii() {
        return false;
    }
    a.to_lowercase() == b.to_lowercase()
}

/// Ponto ou vetor 3D na unidade do desenho.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vetor3D {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vetor3D {
    pub const fn novo(x: f64, y: f64, z: f64) -> Self {
        Vetor3D { x, y, z }
    }

    pub(crate) fn finito(&self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}

/// Ponto 2D na unidade do desenho.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ponto2D {
    pub x: f64,
    pub y: f64,
}

impl Ponto2D {
    pub const fn novo(x: f64, y: f64) -> Self {
        Ponto2D { x, y }
    }

    fn finito(&self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// Grupo do DXF guardado como veio (código e valor em texto), para gravar sem perda.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrupoDxf {
    pub codigo: i32,
    pub valor: String,
}

impl GrupoDxf {
    pub fn novo(codigo: i32, valor: impl Into<String>) -> Self {
        GrupoDxf {
            codigo,
            valor: valor.into(),
        }
    }
}

/// Uma variável de estilo de cota, guardada pelo código de grupo do DXF e o valor em texto.
/// Nas variáveis de seta (341 a 344) o valor é o nome do bloco (vazio = seta cheia).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariavelCota {
    pub codigo: i32,
    pub valor: String,
}

// ---------------------------------------------------------------------------------------
// Entidades
// ---------------------------------------------------------------------------------------

/// Propriedades que toda entidade gráfica tem.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Propriedades {
    pub camada: String,
    /// 0 por bloco, 256 por camada, 1 a 255 ACI.
    pub cor: i32,
    /// Cor verdadeira `0xRRGGBB` (grupo 420).
    pub cor_rgb: Option<u32>,
    /// Vazio = o da camada.
    pub tipo_linha: String,
    pub escala_tipo: f64,
    /// Centésimos de mm; -1 por camada, -2 por bloco, -3 padrão.
    pub espessura: i32,
    pub invisivel: bool,
    /// Normal do plano; (0, 0, 1) no desenho 2D comum.
    pub extrusao: Vetor3D,
}

impl Default for Propriedades {
    fn default() -> Self {
        Propriedades {
            camada: "0".into(),
            cor: COR_POR_CAMADA,
            cor_rgb: None,
            tipo_linha: String::new(),
            escala_tipo: 1.0,
            espessura: ESPESSURA_POR_CAMADA,
            invisivel: false,
            extrusao: Vetor3D::novo(0.0, 0.0, 1.0),
        }
    }
}

impl Propriedades {
    fn finito(&self) -> bool {
        self.escala_tipo.is_finite() && self.extrusao.finito()
    }
}

/// Uma entidade do desenho: identificador, propriedades comuns e a forma.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entidade2D {
    pub id: Id<Entidade2D>,
    pub comuns: Propriedades,
    #[serde(flatten)]
    pub forma: Forma2D,
}

impl Entidade2D {
    /// Entidade nova, com identificador novo e as propriedades padrão.
    pub fn nova(forma: Forma2D) -> Self {
        Self::com_propriedades(forma, Propriedades::default())
    }

    /// Entidade nova com as propriedades dadas.
    pub fn com_propriedades(forma: Forma2D, comuns: Propriedades) -> Self {
        Entidade2D {
            id: Id::novo(),
            comuns,
            forma,
        }
    }

    /// O nome do tipo no DXF (`LINE`, `LWPOLYLINE`...).
    pub fn nome_dxf(&self) -> &str {
        self.forma.nome_dxf()
    }

    /// Todos os números da entidade são finitos (nem `NaN` nem infinito)? Só assim ela cabe no
    /// JSON do projeto e no DXF.
    pub fn numeros_finitos(&self) -> bool {
        self.finito().is_none()
    }

    pub(crate) fn finito(&self) -> Option<&'static str> {
        if !self.comuns.finito() {
            return Some("comuns");
        }
        if self.forma.finito() {
            None
        } else {
            Some("forma")
        }
    }
}

/// As formas de entidade que o documento entende.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "forma", rename_all = "snake_case")]
// A cota e a janela são bem maiores que as outras formas, mas são raras no desenho e ficam
// em `Vec<Entidade2D>`; a indireção de um `Box` complicaria a construção e a leitura delas.
#[allow(clippy::large_enum_variant)]
pub enum Forma2D {
    Linha(Linha),
    Polilinha(Polilinha),
    Circulo(Circulo),
    Arco(Arco),
    Texto(Texto),
    DefinicaoAtributo(DefinicaoAtributo),
    Insercao(Insercao),
    TextoMultilinha(TextoMultilinha),
    Hachura(Hachura),
    Ponto(PontoCad),
    Solido(Solido),
    Cota(Cota),
    Janela(Janela),
    /// Chamada (LEADER): linha com seta que aponta para uma anotação (caso A5 da especificação).
    Chamada(Chamada),
    /// Entidade do DXF que o programa não interpreta mas guarda e regrava como veio
    /// (ELLIPSE, SPLINE, 3DFACE e outras simples do R2000): o tipo e os grupos, sem handles
    /// (5), dono (330), reatores e dicionários (102 ... 102, 360) nem dados estendidos (1000
    /// em diante). O gravador põe handle e dono novos.
    Guardada {
        tipo: String,
        grupos: Vec<GrupoDxf>,
    },
}

impl Forma2D {
    /// O nome do tipo no DXF.
    pub fn nome_dxf(&self) -> &str {
        match self {
            Forma2D::Linha(_) => "LINE",
            Forma2D::Polilinha(_) => "LWPOLYLINE",
            Forma2D::Circulo(_) => "CIRCLE",
            Forma2D::Arco(_) => "ARC",
            Forma2D::Texto(_) => "TEXT",
            Forma2D::DefinicaoAtributo(_) => "ATTDEF",
            Forma2D::Insercao(_) => "INSERT",
            Forma2D::TextoMultilinha(_) => "MTEXT",
            Forma2D::Hachura(_) => "HATCH",
            Forma2D::Ponto(_) => "POINT",
            Forma2D::Solido(_) => "SOLID",
            Forma2D::Cota(_) => "DIMENSION",
            Forma2D::Janela(_) => "VIEWPORT",
            Forma2D::Chamada(_) => "LEADER",
            Forma2D::Guardada { tipo, .. } => tipo,
        }
    }

    fn finito(&self) -> bool {
        match self {
            Forma2D::Linha(l) => l.inicio.finito() && l.fim.finito(),
            Forma2D::Polilinha(p) => {
                p.largura_constante.is_finite()
                    && p.elevacao.is_finite()
                    && p.vertices.iter().all(VerticePoli::finito)
            }
            Forma2D::Circulo(c) => c.centro.finito() && c.raio.is_finite(),
            Forma2D::Arco(a) => {
                a.centro.finito()
                    && a.raio.is_finite()
                    && a.angulo_inicio.is_finite()
                    && a.angulo_fim.is_finite()
            }
            Forma2D::Texto(t) => t.finito(),
            Forma2D::DefinicaoAtributo(d) => d.texto.finito(),
            Forma2D::Insercao(i) => {
                i.posicao.finito()
                    && i.escala.finito()
                    && i.rotacao.is_finite()
                    && i.atributos
                        .iter()
                        .all(|a| a.comuns.finito() && a.texto.finito())
            }
            Forma2D::TextoMultilinha(t) => {
                t.posicao.finito()
                    && t.altura.is_finite()
                    && t.largura_caixa.is_finite()
                    && t.rotacao.is_finite()
                    && t.fator_espacamento.is_finite()
            }
            Forma2D::Hachura(h) => h.finito(),
            Forma2D::Ponto(p) => p.posicao.finito(),
            Forma2D::Solido(s) => s.cantos.iter().all(Vetor3D::finito),
            Forma2D::Cota(c) => c.finito(),
            Forma2D::Janela(j) => {
                j.centro.finito()
                    && j.largura.is_finite()
                    && j.altura.is_finite()
                    && j.centro_vista.finito()
                    && j.direcao.finito()
                    && j.alvo.finito()
                    && j.altura_vista.is_finite()
                    && j.giro.is_finite()
            }
            Forma2D::Chamada(c) => c.finito(),
            Forma2D::Guardada { .. } => true,
        }
    }
}

/// Linha (LINE).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Linha {
    pub inicio: Vetor3D,
    pub fim: Vetor3D,
}

/// Vértice de polilinha.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VerticePoli {
    pub x: f64,
    pub y: f64,
    pub largura_inicio: f64,
    pub largura_fim: f64,
    /// Tangente de 1/4 do ângulo do arco até o próximo vértice.
    pub bojo: f64,
}

impl VerticePoli {
    /// Vértice sem larguras.
    pub const fn novo(x: f64, y: f64, bojo: f64) -> Self {
        VerticePoli {
            x,
            y,
            largura_inicio: 0.0,
            largura_fim: 0.0,
            bojo,
        }
    }

    fn finito(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.largura_inicio.is_finite()
            && self.largura_fim.is_finite()
            && self.bojo.is_finite()
    }
}

/// Polilinha leve (LWPOLYLINE).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Polilinha {
    pub vertices: Vec<VerticePoli>,
    pub fechada: bool,
    pub largura_constante: f64,
    pub elevacao: f64,
}

impl Polilinha {
    /// Acrescenta um vértice sem larguras.
    pub fn acrescentar(&mut self, x: f64, y: f64, bojo: f64) {
        self.vertices.push(VerticePoli::novo(x, y, bojo));
    }
}

/// Círculo (CIRCLE).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Circulo {
    pub centro: Vetor3D,
    pub raio: f64,
}

/// Arco (ARC): ângulos em graus, no sentido anti-horário.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Arco {
    pub centro: Vetor3D,
    pub raio: f64,
    pub angulo_inicio: f64,
    pub angulo_fim: f64,
}

/// Texto de uma linha (TEXT), e a base do valor de atributo e da definição de atributo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Texto {
    /// Ponto de inserção (grupo 10).
    pub posicao: Vetor3D,
    /// Grupo 11, usado quando o alinhamento não é o padrão.
    pub ponto_alinhamento: Vetor3D,
    pub altura: f64,
    pub rotacao: f64,
    pub fator_largura: f64,
    pub inclinacao: f64,
    pub valor: String,
    pub estilo: String,
    /// 0 esquerda, 1 centro, 2 direita, 3 alinhado, 4 meio, 5 ajustado.
    pub alinhamento_h: i32,
    /// 0 base, 1 embaixo, 2 meio, 3 em cima.
    pub alinhamento_v: i32,
    /// Grupo 71.
    pub espelho: i32,
}

impl Default for Texto {
    fn default() -> Self {
        Texto {
            posicao: Vetor3D::default(),
            ponto_alinhamento: Vetor3D::default(),
            altura: 1.0,
            rotacao: 0.0,
            fator_largura: 1.0,
            inclinacao: 0.0,
            valor: String::new(),
            estilo: "Standard".into(),
            alinhamento_h: 0,
            alinhamento_v: 0,
            espelho: 0,
        }
    }
}

impl Texto {
    /// O ponto de alinhamento só vale (e só é gravado) quando o alinhamento não é o padrão.
    pub fn usa_ponto_alinhamento(&self) -> bool {
        self.alinhamento_h != 0 || self.alinhamento_v != 0
    }

    fn finito(&self) -> bool {
        self.posicao.finito()
            && self.ponto_alinhamento.finito()
            && self.altura.is_finite()
            && self.rotacao.is_finite()
            && self.fator_largura.is_finite()
            && self.inclinacao.is_finite()
    }
}

/// Definição de atributo dentro de um bloco (ATTDEF). O valor do texto é o valor padrão.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DefinicaoAtributo {
    pub texto: Texto,
    pub etiqueta: String,
    /// Grupo 70: 1 invisível, 2 constante, 4 verificar, 8 predefinido.
    pub opcoes: i32,
    pub pergunta: String,
}

/// Valor de atributo dentro de uma inserção (ATTRIB). Não é uma entidade do desenho (não
/// tem `Id`): pertence à [`Insercao`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Atributo {
    pub comuns: Propriedades,
    pub texto: Texto,
    pub etiqueta: String,
    /// Grupo 70: 1 invisível, 2 constante, 4 verificar, 8 predefinido.
    pub opcoes: i32,
}

/// Inserção de bloco (INSERT), com os valores de atributo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Insercao {
    pub nome_bloco: String,
    pub posicao: Vetor3D,
    pub escala: Vetor3D,
    pub rotacao: f64,
    pub atributos: Vec<Atributo>,
}

impl Default for Insercao {
    fn default() -> Self {
        Insercao {
            nome_bloco: String::new(),
            posicao: Vetor3D::default(),
            escala: Vetor3D::novo(1.0, 1.0, 1.0),
            rotacao: 0.0,
            atributos: Vec::new(),
        }
    }
}

impl Insercao {
    /// O atributo com a etiqueta (sem diferença de maiúsculas).
    pub fn atributo(&self, etiqueta: &str) -> Option<&Atributo> {
        self.atributos
            .iter()
            .find(|a| mesmo_nome(&a.etiqueta, etiqueta))
    }
}

/// Texto de várias linhas (MTEXT). `valor` guarda o texto com os códigos de formato do DXF
/// (`\P` quebra de linha, `\H` altura, chaves de grupo etc.).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextoMultilinha {
    pub posicao: Vetor3D,
    pub altura: f64,
    /// Grupo 41; 0 = sem quebra automática.
    pub largura_caixa: f64,
    /// Grupo 71: 1 a 9 (1 em cima à esquerda, 5 meio, 9 embaixo à direita).
    pub anexo: i32,
    /// Grupo 72: 1 esquerda para direita, 3 cima para baixo, 5 pelo estilo.
    pub direcao: i32,
    /// Graus.
    pub rotacao: f64,
    pub valor: String,
    pub estilo: String,
    /// Grupo 73: 1 pelo menos, 2 exato.
    pub estilo_espacamento: i32,
    /// Grupo 44.
    pub fator_espacamento: f64,
}

impl Default for TextoMultilinha {
    fn default() -> Self {
        TextoMultilinha {
            posicao: Vetor3D::default(),
            altura: 2.5,
            largura_caixa: 0.0,
            anexo: 1,
            direcao: 1,
            rotacao: 0.0,
            valor: String::new(),
            estilo: "Standard".into(),
            estilo_espacamento: 1,
            fator_espacamento: 1.0,
        }
    }
}

/// Uma borda de contorno de hachura (quando o contorno não é polilinha).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum BordaHachura {
    /// Tipo 1 do DXF.
    Linha { inicio: Ponto2D, fim: Ponto2D },
    /// Tipo 2.
    Arco {
        centro: Ponto2D,
        raio: f64,
        angulo_inicio: f64,
        angulo_fim: f64,
        anti_horario: bool,
    },
    /// Tipo 3: `eixo_maior` é a ponta do eixo maior relativa ao centro; `razao` é eixo menor
    /// / eixo maior.
    Elipse {
        centro: Ponto2D,
        eixo_maior: Ponto2D,
        razao: f64,
        angulo_inicio: f64,
        angulo_fim: f64,
        anti_horario: bool,
    },
    /// Tipo 4. `pesos` só tem valores se `racional` (um por ponto de controle).
    Spline {
        grau: i32,
        racional: bool,
        periodica: bool,
        nos: Vec<f64>,
        controle: Vec<Ponto2D>,
        pesos: Vec<f64>,
    },
}

impl BordaHachura {
    fn finito(&self) -> bool {
        match self {
            BordaHachura::Linha { inicio, fim } => inicio.finito() && fim.finito(),
            BordaHachura::Arco {
                centro,
                raio,
                angulo_inicio,
                angulo_fim,
                ..
            } => {
                centro.finito()
                    && raio.is_finite()
                    && angulo_inicio.is_finite()
                    && angulo_fim.is_finite()
            }
            BordaHachura::Elipse {
                centro,
                eixo_maior,
                razao,
                angulo_inicio,
                angulo_fim,
                ..
            } => {
                centro.finito()
                    && eixo_maior.finito()
                    && razao.is_finite()
                    && angulo_inicio.is_finite()
                    && angulo_fim.is_finite()
            }
            BordaHachura::Spline {
                nos,
                controle,
                pesos,
                ..
            } => {
                nos.iter().all(|n| n.is_finite())
                    && controle.iter().all(Ponto2D::finito)
                    && pesos.iter().all(|p| p.is_finite())
            }
        }
    }
}

/// Um contorno de hachura.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ContornoHachura {
    /// 1 externo, 2 polilinha, 16 mais externo.
    pub flags: i32,
    /// Contorno em polilinha (`flags` com o bit 2): vértices com bojo.
    pub vertices: Vec<VerticePoli>,
    pub fechado: bool,
    /// Contorno sem polilinha: as bordas.
    pub bordas: Vec<BordaHachura>,
}

impl ContornoHachura {
    /// O contorno é uma polilinha (bit 2 de `flags`).
    pub fn e_polilinha(&self) -> bool {
        self.flags & 2 != 0
    }
}

/// Uma família de linhas do padrão (como uma linha do arquivo .pat, já em escala).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LinhaPadrao {
    /// Graus.
    pub angulo: f64,
    pub base: Ponto2D,
    pub deslocamento: Ponto2D,
    /// Traço > 0, espaço < 0, ponto = 0.
    pub tracos: Vec<f64>,
}

/// Hachura (HATCH): contornos e padrão. Lida e gravada sem associação.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hachura {
    /// SOLID, ANSI31, _USER...
    pub nome_padrao: String,
    pub solida: bool,
    /// Só na leitura (sempre `false` depois dela): a hachura é gravada sem associação.
    pub associativa: bool,
    /// Grupo 75: 0 normal, 1 externo, 2 ignorar ilhas.
    pub estilo: i32,
    /// Grupo 76: 0 do usuário, 1 predefinido, 2 personalizado.
    pub tipo_padrao: i32,
    /// Graus.
    pub angulo: f64,
    /// No padrão do usuário é o espaçamento.
    pub escala: f64,
    pub dupla: bool,
    pub elevacao: f64,
    pub contornos: Vec<ContornoHachura>,
    pub linhas: Vec<LinhaPadrao>,
    pub sementes: Vec<Ponto2D>,
}

impl Default for Hachura {
    /// Hachura sólida com estilo 1 (externo), como o programa cria.
    fn default() -> Self {
        let mut h = Hachura {
            nome_padrao: String::new(),
            solida: true,
            associativa: false,
            estilo: 1,
            tipo_padrao: 1,
            angulo: 0.0,
            escala: 1.0,
            dupla: false,
            elevacao: 0.0,
            contornos: Vec::new(),
            linhas: Vec::new(),
            sementes: Vec::new(),
        };
        h.definir_solida();
        h
    }
}

impl Hachura {
    /// Padrão sólido (SOLID), sem linhas de padrão.
    pub fn definir_solida(&mut self) {
        self.nome_padrao = "SOLID".into();
        self.solida = true;
        self.tipo_padrao = 1;
        self.angulo = 0.0;
        self.escala = 1.0;
        self.dupla = false;
        self.linhas.clear();
    }

    /// Padrão do usuário: linhas paralelas no ângulo, com o espaçamento; `dupla` cruza a 90
    /// graus. É o mesmo que `-HATCH P U` no AutoCAD.
    pub fn definir_usuario(&mut self, angulo: f64, espacamento: f64, dupla: bool) {
        self.nome_padrao = "_USER".into();
        self.solida = false;
        self.tipo_padrao = 0;
        self.angulo = angulo;
        self.escala = espacamento;
        self.dupla = dupla;
        self.linhas.clear();
        let mut uma = |a: f64| {
            let rad = a.to_radians();
            self.linhas.push(LinhaPadrao {
                angulo: a,
                base: Ponto2D::novo(0.0, 0.0),
                // Deslocamento = (0, espaçamento) girado no ângulo da linha.
                deslocamento: Ponto2D::novo(-espacamento * rad.sin(), espacamento * rad.cos()),
                tracos: Vec::new(),
            });
        };
        uma(angulo);
        if dupla {
            uma(angulo + 90.0);
        }
    }

    /// Contorno a partir de uma polilinha (fechado). `externo` marca o contorno de fora.
    pub fn acrescentar_polilinha(&mut self, polilinha: &Polilinha, externo: bool) {
        self.contornos.push(ContornoHachura {
            flags: if externo { 3 } else { 2 },
            vertices: polilinha.vertices.clone(),
            fechado: true,
            bordas: Vec::new(),
        });
    }

    /// Contorno de um círculo inteiro (uma borda de arco).
    pub fn acrescentar_circulo(&mut self, centro: Ponto2D, raio: f64, externo: bool) {
        self.contornos.push(ContornoHachura {
            flags: i32::from(externo),
            vertices: Vec::new(),
            fechado: false,
            bordas: vec![BordaHachura::Arco {
                centro,
                raio,
                angulo_inicio: 0.0,
                angulo_fim: 360.0,
                anti_horario: true,
            }],
        });
    }

    fn finito(&self) -> bool {
        self.angulo.is_finite()
            && self.escala.is_finite()
            && self.elevacao.is_finite()
            && self.sementes.iter().all(Ponto2D::finito)
            && self.contornos.iter().all(|c| {
                c.vertices.iter().all(VerticePoli::finito)
                    && c.bordas.iter().all(BordaHachura::finito)
            })
            && self.linhas.iter().all(|l| {
                l.angulo.is_finite()
                    && l.base.finito()
                    && l.deslocamento.finito()
                    && l.tracos.iter().all(|t| t.is_finite())
            })
    }
}

/// Ponto solto (POINT). As cotas do AutoCAD põem pontos de definição na camada Defpoints.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PontoCad {
    pub posicao: Vetor3D,
}

/// Sólido de 3 ou 4 cantos (SOLID), na ordem do DXF: o contorno é 1, 2, 4, 3. Com 3 cantos, o
/// 4º é igual ao 3º. As setas das cotas são sólidos.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Solido {
    pub cantos: [Vetor3D; 4],
}

/// Tipo da cota: os 3 bits baixos do grupo 70 do DXF (a ordem dos valores é a do DXF).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoCota {
    #[default]
    Linear = 0,
    Alinhada = 1,
    Angular2Linhas = 2,
    Diametro = 3,
    Raio = 4,
    Angular3Pontos = 5,
    Ordenada = 6,
}

impl TipoCota {
    /// O tipo pelos bits baixos do grupo 70 (valor 7, que não existe, vale como 6).
    pub fn de_bits(bits: i32) -> Self {
        match bits & 7 {
            0 => TipoCota::Linear,
            1 => TipoCota::Alinhada,
            2 => TipoCota::Angular2Linhas,
            3 => TipoCota::Diametro,
            4 => TipoCota::Raio,
            5 => TipoCota::Angular3Pontos,
            _ => TipoCota::Ordenada,
        }
    }

    /// Os bits do grupo 70.
    pub fn bits(self) -> i32 {
        self as i32
    }
}

/// Ligação de uma ponta da cota a uma entidade: um `AcDbOsnapPointRef` do objeto DIMASSOC do
/// DXF. `entidade` vazia = ponta solta.
///
/// Tipo de osnap (72), como o AutoCAD 2020 grava: 1 fim, 2 meio, 3 centro, 4 ponto (nó), 5
/// quadrante, 7 inserção, 13 início. Marcador (91): na polilinha, o número do segmento (1 =
/// do vértice 0 ao 1); 0 nas outras. Parâmetro (40): na linha e na polilinha 0 no início e 1
/// no fim; no arco e no círculo o ângulo em radianos. Ponto (10): o AutoCAD grava 0,0,0 ou
/// 0,0,2E50 (fim e início).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LigacaoCota {
    pub entidade: Option<Id<Entidade2D>>,
    /// Grupo 72.
    pub osnap: i32,
    /// Grupo 73 (o AutoCAD grava 2).
    pub subentidade: i32,
    /// Grupo 91.
    pub marcador: i32,
    /// Grupo 40.
    pub parametro: f64,
    /// Grupo 10/20/30.
    pub ponto: Vetor3D,
    /// Grupo 75.
    pub ultimo: i32,
    /// A ponta ligada a um ponto de um objeto do projeto (parede, abertura ou móvel), em vez de
    /// uma entidade 2D (etapa 4B). Fica fora do JSON quando não existe: o arquivo de quem não usa
    /// a novidade não muda. Vale só se `entidade` está vazia (a entidade tem precedência). O DXF
    /// não tem como gravar isto: a ponta sai sem ligação (o gravador usa a regra por posição).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objeto: Option<LigacaoObjeto>,
}

/// Qual ponto de um objeto do projeto a ponta de uma cota segue. Os pontos são dados no sistema
/// do próprio objeto (a parede por eixo e face, o móvel por caixa local), de modo que a posição
/// no desenho sai da geometria **atual** do projeto, e não de uma coordenada guardada.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum ReferenciaObjeto {
    /// Parede: a ponta do eixo (`fim`: a final), a face (0 ou 1, `f[0] < f[1]` ao longo da
    /// normal à esquerda; 2 = o próprio eixo) e a altura (`topo`: no alto da parede; senão, no
    /// piso). Nas faces 0 e 1 a ponta já leva a junção (esquadria ou encosto) com as paredes
    /// vizinhas; no eixo (2) é o ponto exato do começo ou do fim.
    Parede { fim: bool, face: u8, topo: bool },
    /// Parede: o meio do comprimento do eixo, numa das faces (0 ou 1), **sem** a junção: serve
    /// para medir a espessura (os dois pontos, um em cada face, ficam frente a frente).
    ParedeNoMeio { face: u8 },
    /// Abertura: a borda do vão (`fim`: a de maior distância ao início da parede), a face da
    /// parede dona (0, 1 ou 2 = o eixo) e a altura (`topo`: o alto do vão; senão, a base dele).
    Abertura { fim: bool, face: u8, topo: bool },
    /// Móvel: um canto da caixa das chapas, em eixos do móvel (`x_max`: o lado de maior X, e
    /// assim por diante). A frente fica em Y mínimo.
    Movel {
        x_max: bool,
        y_max: bool,
        z_max: bool,
    },
    /// Nível (formato 22, item 2 do caderno D7): a cota do piso (`topo`: falso) ou a do topo do
    /// pé-direito (piso + pé-direito). Não tem posição no plano: a ponta vai ao começo do plano de
    /// corte (`fim`: falso, em `de`) ou ao fim dele (`fim`: verdadeiro, em `ate`). Só vale no corte.
    Nivel { topo: bool, fim: bool },
    /// Laje (formato 22): a face de cima (`topo`) ou a de baixo (cima menos a espessura), na
    /// ponta `fim` do corte. Cota relativa ao piso do nível da laje. Só vale no corte.
    Laje { topo: bool, fim: bool },
    /// Forro de um cômodo (formato 22): a face de baixo (`topo` falso: a altura do forro) ou a de
    /// cima (altura mais a espessura), na ponta `fim` do corte. Só vale no corte.
    Forro { topo: bool, fim: bool },
    /// Cobertura (formato 22): a base do telhado (pé-direito do nível, `topo` falso) ou a cumeeira
    /// (topo da maior água mais a espessura do telhado), na ponta `fim` do corte. Só vale no corte.
    Cobertura { topo: bool, fim: bool },
    /// Chapa (D8, formato 26): um canto da caixa da chapa no sistema LOCAL dela (X comprimento, Y
    /// largura, Z espessura; `x_max`: o lado de maior X, e assim por diante). O objeto é o da
    /// tabela `Chapas`. A posição sai da chapa no móvel e do móvel no projeto.
    Chapa {
        x_max: bool,
        y_max: bool,
        z_max: bool,
    },
}

/// A ligação de uma ponta de cota a um ponto de um objeto do projeto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LigacaoObjeto {
    /// O objeto (a tabela e o `Id`). Se ele deixa de existir a ligação é solta, com aviso.
    pub objeto: crate::objeto::IdQualquer,
    pub referencia: ReferenciaObjeto,
    /// Qual vista do desenho a ponta está: 0 na planta, na elevação e no corte; no detalhe do
    /// móvel, 0 = frontal, 1 = superior, 2 = lateral esquerda. Na marcenaria (formato 26), a vista
    /// externa usa o mesmo 0/1/2 do detalhe; a ficha de peça usa 0 para a face principal, 1 para a
    /// face oposta, 2 para a borda C1, 3 para a borda C2, 4 para a borda L1 e 5 para a borda L2; as
    /// demais vistas usam 0.
    #[serde(default, skip_serializing_if = "vista_zero")]
    pub vista: u8,
}

fn vista_zero(v: &u8) -> bool {
    *v == 0
}

/// Cota (DIMENSION). O desenho dela (linhas, setas, texto) fica num bloco anônimo `*Dn`; a
/// cota guarda os pontos que a definem, como no DXF.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cota {
    pub tipo: TipoCota,
    /// Grupo 2; vazio = sem bloco (a cota não é gravada).
    pub nome_bloco: String,
    /// Grupo 3 (DIMSTYLE).
    pub estilo: String,
    /// Grupo 1: vazio = a medida; `<>` marca onde entra a medida.
    pub texto: String,
    /// Grupo 10.
    pub ponto_definicao: Vetor3D,
    /// Grupo 11: meio do texto.
    pub ponto_texto: Vetor3D,
    /// Grupos 13 a 16. Linear e alinhada: 13 e 14 são as origens das linhas de chamada. Raio
    /// e diâmetro: 15. Angular: 13 a 16. Ordenada: 13 o ponto, 14 a ponta da guia.
    pub ponto13: Vetor3D,
    pub ponto14: Vetor3D,
    pub ponto15: Vetor3D,
    pub ponto16: Vetor3D,
    /// Grupo 42; radianos na angular. Na linear e na alinhada é a medida sem o DIMLFAC.
    pub medida: f64,
    /// Grupo 50, graus (linear).
    pub rotacao: f64,
    /// Grupo 53, graus.
    pub rotacao_texto: f64,
    /// Grupo 40 (raio e diâmetro).
    pub comprimento_guia: f64,
    /// Grupo 71.
    pub anexo: i32,
    /// Bit 64 do grupo 70.
    pub ordenada_em_x: bool,
    /// Bit 128: texto fora da posição padrão.
    pub texto_movido: bool,
    /// Ajustes só desta cota (XDATA ACAD/DSTYLE do DXF): variáveis do estilo com outro valor,
    /// pelo mesmo código de grupo do DIMSTYLE. Valem mais que o estilo.
    pub ajustes: Vec<VariavelCota>,
    /// O bloco `*D` não acompanha mais a cota: refazer antes de mostrar e de gravar (etapa 2
    /// do CAD 2D). A leitura do DXF deixa `false`.
    #[serde(default)]
    pub desatualizada: bool,
    /// Cota associativa (DIMASSOC): uma ligação por ponto de referência, pelo bit do grupo 90
    /// (bit 0 = `ligacoes[0]` ... bit 3 = `ligacoes[3]`). Linear e alinhada: 0 = origem 13, 1
    /// = origem 14. Raio e diâmetro: só a 1, o centro do círculo. Angular de 2 linhas: as
    /// quatro pontas.
    pub ligacoes: [LigacaoCota; 4],
    /// Grupo 70 do DIMASSOC, guardado como veio.
    pub ligacao_espaco: i32,
    /// Grupo 71 do DIMASSOC, guardado como veio.
    pub ligacao_rotacao: i32,
}

impl Default for Cota {
    fn default() -> Self {
        Cota {
            tipo: TipoCota::Linear,
            nome_bloco: String::new(),
            estilo: "Standard".into(),
            texto: String::new(),
            ponto_definicao: Vetor3D::default(),
            ponto_texto: Vetor3D::default(),
            ponto13: Vetor3D::default(),
            ponto14: Vetor3D::default(),
            ponto15: Vetor3D::default(),
            ponto16: Vetor3D::default(),
            medida: 0.0,
            rotacao: 0.0,
            rotacao_texto: 0.0,
            comprimento_guia: 0.0,
            anexo: 5,
            ordenada_em_x: false,
            texto_movido: false,
            ajustes: Vec::new(),
            desatualizada: false,
            ligacoes: [LigacaoCota::default(); 4],
            ligacao_espaco: 0,
            ligacao_rotacao: 0,
        }
    }
}

impl Cota {
    /// Tem alguma ponta ligada?
    pub fn ligada(&self) -> bool {
        self.ligacoes.iter().any(|l| l.entidade.is_some())
    }

    /// O ajuste da cota para o código, se houver.
    pub fn ajuste(&self, codigo: i32) -> Option<&str> {
        achar_variavel(&self.ajustes, codigo)
    }

    /// Define o ajuste (troca o valor se o código já existe, senão acrescenta no fim).
    pub fn ajustar(&mut self, codigo: i32, valor: impl Into<String>) {
        definir_variavel(&mut self.ajustes, codigo, valor.into());
    }

    /// Tira o ajuste do código.
    pub fn remover_ajuste(&mut self, codigo: i32) {
        remover_variavel(&mut self.ajustes, codigo);
    }

    fn finito(&self) -> bool {
        [
            &self.ponto_definicao,
            &self.ponto_texto,
            &self.ponto13,
            &self.ponto14,
            &self.ponto15,
            &self.ponto16,
        ]
        .into_iter()
        .all(Vetor3D::finito)
            && self.medida.is_finite()
            && self.rotacao.is_finite()
            && self.rotacao_texto.is_finite()
            && self.comprimento_guia.is_finite()
            && self
                .ligacoes
                .iter()
                .all(|l| l.parametro.is_finite() && l.ponto.finito())
    }
}

fn achar_variavel(lista: &[VariavelCota], codigo: i32) -> Option<&str> {
    lista
        .iter()
        .find(|v| v.codigo == codigo)
        .map(|v| v.valor.as_str())
}

fn definir_variavel(lista: &mut Vec<VariavelCota>, codigo: i32, valor: String) {
    match lista.iter_mut().find(|v| v.codigo == codigo) {
        Some(v) => v.valor = valor,
        None => lista.push(VariavelCota { codigo, valor }),
    }
}

fn remover_variavel(lista: &mut Vec<VariavelCota>, codigo: i32) {
    lista.retain(|v| v.codigo != codigo);
}

/// Janela do papel (VIEWPORT): retângulo da folha que mostra o modelo em escala. A de número
/// 1 é a janela da própria folha e não mostra o modelo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Janela {
    /// Grupo 10: meio do retângulo, na folha.
    pub centro: Vetor3D,
    /// Grupos 40 e 41, na folha.
    pub largura: f64,
    pub altura: f64,
    /// Grupo 68: 0 = desligada.
    pub estado: i32,
    /// Grupo 69.
    pub numero: i32,
    /// Grupos 12 e 22: ponto do modelo no meio da janela (em relação ao alvo).
    pub centro_vista: Vetor3D,
    /// Grupos 16, 26, 36: (0, 0, 1) = vista de cima.
    pub direcao: Vetor3D,
    /// Grupos 17, 27, 37.
    pub alvo: Vetor3D,
    /// Grupo 45: altura do modelo que cabe na janela.
    pub altura_vista: f64,
    /// Grupo 51, graus.
    pub giro: f64,
    /// Todos os grupos da subclasse AcDbViewport como vieram (sem handles), na ordem do
    /// arquivo. Na gravação, os campos acima valem no lugar dos grupos de mesmo código.
    pub grupos: Vec<GrupoDxf>,
    /// Camadas congeladas só nesta janela (331 no R2018, 341 no R2000), por nome.
    pub camadas_congeladas: Vec<String>,
    /// Contorno que recorta a janela (340): polilinha ou círculo da mesma folha. `None` =
    /// recorte pelo retângulo.
    pub contorno: Option<Id<Entidade2D>>,
    /// A vista nomeada do projeto que a janela mostra (etapa 6A). `None` (e ausente no JSON, para
    /// os arquivos antigos não mudarem à toa): a janela mostra o modelo do próprio desenho, como
    /// sempre. Com vista, a exibição gera a vista do modelo atual e a põe no papel na escala dela.
    ///
    /// **A referência é solta**: apontar para uma vista que não existe (apagada, ou nunca
    /// existiu) é permitido no dado; a exibição mostra só a borda da janela, com um aviso.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vista: Option<Id<DefinicaoDeVista>>,
    /// Trava contra mexer: janela travada não se move, não se redimensiona e não muda a vista nem
    /// o enquadramento (etapa 6A). Ausente no JSON quando `false`.
    #[serde(default, skip_serializing_if = "janela_destravada")]
    pub travada: bool,
}

fn janela_destravada(travada: &bool) -> bool {
    !*travada
}

impl Default for Janela {
    fn default() -> Self {
        Janela {
            centro: Vetor3D::default(),
            largura: 0.0,
            altura: 0.0,
            estado: 1,
            numero: 2,
            centro_vista: Vetor3D::default(),
            direcao: Vetor3D::novo(0.0, 0.0, 1.0),
            alvo: Vetor3D::default(),
            altura_vista: 0.0,
            giro: 0.0,
            grupos: Vec::new(),
            camadas_congeladas: Vec::new(),
            contorno: None,
            vista: None,
            travada: false,
        }
    }
}

impl Janela {
    /// Altura na folha / altura no modelo (1/20 = 0,05). Zero se a vista não tem altura.
    pub fn escala(&self) -> f64 {
        if self.altura_vista > 0.0 {
            self.altura / self.altura_vista
        } else {
            0.0
        }
    }

    /// A camada está congelada só nesta janela? (nome sem diferença de maiúsculas)
    pub fn congela_camada(&self, nome: &str) -> bool {
        self.camadas_congeladas.iter().any(|c| mesmo_nome(c, nome))
    }
}

/// Chamada (LEADER): uma linha de vértices, normalmente com seta na primeira ponta, que aponta
/// para uma anotação (texto, MTEXT, tolerância ou bloco) da mesma lista. O desenho do texto é da
/// entidade ligada; aqui ficam o caminho, a direção do gancho e a ligação (caso A5 da
/// especificação de comportamento). A normal do plano é a extrusão das propriedades comuns
/// (grupos 210, 220 e 230).
///
/// No JSON a forma é `"forma": "chamada"`; todos os campos têm valor padrão, e a ligação só é
/// escrita quando existe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chamada {
    /// Grupo 3: nome do estilo de cota (DIMSTYLE) que dá o tamanho da seta.
    pub estilo: String,
    /// Grupo 71: com seta na primeira ponta.
    pub seta: bool,
    /// Grupo 72: 0 segmentos retos, 1 curva (spline).
    pub caminho: i32,
    /// Grupo 73: o que a chamada aponta. 0 texto, 1 tolerância, 2 bloco, 3 nada.
    pub tipo_anotacao: i32,
    /// Grupo 74: 0 gancho no sentido contrário ao do vetor horizontal, 1 no mesmo sentido.
    pub direcao_gancho: i32,
    /// Grupo 75: tem linha de gancho (a perna horizontal junto do texto).
    pub com_gancho: bool,
    /// Grupo 40: altura da anotação.
    pub altura_anotacao: f64,
    /// Grupo 41: largura da anotação.
    pub largura_anotacao: f64,
    /// Grupos 10, 20 e 30 repetidos: os vértices, da seta para a anotação.
    pub vertices: Vec<Vetor3D>,
    /// Grupo 77: cor da chamada quando o DIMCLRD do estilo é "por bloco".
    pub cor_da_chamada: i32,
    /// Grupo 340: a anotação ligada (entidade da mesma lista), se houver.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anotacao: Option<Id<Entidade2D>>,
    /// Grupos 211, 212 e 213, nesta ordem: a direção "horizontal" da chamada e os deslocamentos
    /// do último vértice em relação ao ponto de inserção do bloco e ao ponto da anotação.
    pub direcao_horizontal: Vetor3D,
    pub deslocamento_do_bloco: Vetor3D,
    pub deslocamento_da_anotacao: Vetor3D,
}

impl Default for Chamada {
    fn default() -> Self {
        Chamada {
            estilo: "Standard".into(),
            seta: true,
            caminho: 0,
            tipo_anotacao: 3,
            direcao_gancho: 0,
            com_gancho: false,
            altura_anotacao: 0.0,
            largura_anotacao: 0.0,
            vertices: Vec::new(),
            cor_da_chamada: 0,
            anotacao: None,
            direcao_horizontal: Vetor3D::novo(1.0, 0.0, 0.0),
            deslocamento_do_bloco: Vetor3D::default(),
            deslocamento_da_anotacao: Vetor3D::default(),
        }
    }
}

impl Chamada {
    fn finito(&self) -> bool {
        self.altura_anotacao.is_finite()
            && self.largura_anotacao.is_finite()
            && self.vertices.iter().all(Vetor3D::finito)
            && self.direcao_horizontal.finito()
            && self.deslocamento_do_bloco.finito()
            && self.deslocamento_da_anotacao.finito()
    }
}

// ---------------------------------------------------------------------------------------
// Tabelas, blocos e folhas
// ---------------------------------------------------------------------------------------

/// Camada (LAYER).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camada {
    pub nome: String,
    /// ACI de 1 a 255 (o sinal do grupo 62 do DXF vira `ligada`).
    pub cor: i32,
    pub cor_rgb: Option<u32>,
    pub tipo_linha: String,
    /// Centésimos de mm; -3 = padrão.
    pub espessura: i32,
    pub ligada: bool,
    pub congelada: bool,
    pub travada: bool,
    pub imprime: bool,
}

impl Camada {
    pub fn nova(nome: impl Into<String>) -> Self {
        Camada {
            nome: nome.into(),
            cor: 7,
            cor_rgb: None,
            tipo_linha: "Continuous".into(),
            espessura: ESPESSURA_PADRAO,
            ligada: true,
            congelada: false,
            travada: false,
            imprime: true,
        }
    }
}

/// Tipo de linha (LTYPE).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TipoLinha {
    pub nome: String,
    pub descricao: String,
    /// Traço > 0, espaço < 0, ponto = 0, em unidades do desenho.
    pub elementos: Vec<f64>,
}

impl TipoLinha {
    pub fn novo(nome: impl Into<String>) -> Self {
        TipoLinha {
            nome: nome.into(),
            descricao: String::new(),
            elementos: Vec::new(),
        }
    }

    /// Soma dos comprimentos dos elementos (em valor absoluto).
    pub fn comprimento_padrao(&self) -> f64 {
        self.elementos.iter().map(|e| e.abs()).sum()
    }
}

/// Estilo de texto (STYLE).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EstiloTexto {
    pub nome: String,
    pub fonte: String,
    pub fonte_grande: String,
    /// 0 = altura variável.
    pub altura: f64,
    pub fator_largura: f64,
    pub inclinacao: f64,
    /// Grupo 71.
    pub geracao: i32,
    /// Grupo 42.
    pub ultima_altura: f64,
}

impl EstiloTexto {
    pub fn novo(nome: impl Into<String>) -> Self {
        EstiloTexto {
            nome: nome.into(),
            fonte: "arial.ttf".into(),
            fonte_grande: String::new(),
            altura: 0.0,
            fator_largura: 1.0,
            inclinacao: 0.0,
            geracao: 0,
            ultima_altura: 2.5,
        }
    }
}

/// Estilo de cota (DIMSTYLE). Guarda as variáveis numéricas e de texto, os blocos de seta pelo
/// nome (341 a 344; vazio = seta cheia) e o estilo de texto (DIMTXSTY, grupo 340) pelo nome.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EstiloCota {
    pub nome: String,
    /// Nome do estilo de texto da cota (DIMTXSTY, grupo 340 do DIMSTYLE: no arquivo é o
    /// handle do estilo, aqui o nome). Vazio vale `Standard`. No JSON, `Standard` não é
    /// escrito, e o campo que falta vale `Standard`: os documentos do formato v3 criados antes
    /// de o campo existir abrem como estavam e voltam com os mesmos bytes.
    #[serde(
        default = "nome_estilo_padrao",
        skip_serializing_if = "e_estilo_padrao"
    )]
    pub estilo_texto: String,
    pub variaveis: Vec<VariavelCota>,
}

fn nome_estilo_padrao() -> String {
    "Standard".to_owned()
}

fn e_estilo_padrao(nome: &String) -> bool {
    nome == "Standard"
}

impl EstiloCota {
    /// Estilo vazio: toda variável vale o padrão do AutoCAD.
    pub fn novo(nome: impl Into<String>) -> Self {
        EstiloCota {
            nome: nome.into(),
            estilo_texto: nome_estilo_padrao(),
            variaveis: Vec::new(),
        }
    }

    /// Estilo de cota novo do programa, com DIMZIN, DIMDEC e DIMDSEP explícitos: o número sai
    /// sem zeros à direita, com duas casas e ponto (DIMZIN 78 = 8, DIMDEC 271 = 2, DIMDSEP
    /// 278 = 46), e o texto acima da linha e alinhado a ela (DIMTAD 77 = 1, DIMTIH 73 = 0,
    /// DIMTOH 74 = 0). Os valores em mm que o programa usa também são explícitos: DIMASZ 41 =
    /// 2,5, DIMEXO 42 = 0,625, DIMEXE 44 = 1,25, DIMTXT 140 = 2,5 e DIMGAP 147 = 0,625 (o
    /// padrão do AutoCAD seria 0,18 etc.). Variável que falta no estilo vale o padrão do
    /// AutoCAD.
    pub fn padrao(nome: impl Into<String>) -> Self {
        let mut e = EstiloCota::novo(nome);
        for (codigo, valor) in [
            (73, "0"),
            (74, "0"),
            (77, "1"),
            (41, "2.5"),
            (42, "0.625"),
            (44, "1.25"),
            (78, "8"),
            (140, "2.5"),
            (147, "0.625"),
            (271, "2"),
            (278, "46"),
        ] {
            e.definir(codigo, valor);
        }
        e
    }

    /// O valor da variável como número; `padrao` se o estilo não a define ou ela não é um
    /// número.
    pub fn numero(&self, codigo: i32, padrao: f64) -> f64 {
        self.variaveis
            .iter()
            .filter(|v| v.codigo == codigo)
            .find_map(|v| v.valor.trim().parse::<f64>().ok().filter(|n| n.is_finite()))
            .unwrap_or(padrao)
    }

    /// O valor (em texto) da variável, se o estilo a define.
    pub fn valor(&self, codigo: i32) -> Option<&str> {
        achar_variavel(&self.variaveis, codigo)
    }

    /// Define a variável (troca o valor se já existe, senão acrescenta no fim).
    pub fn definir(&mut self, codigo: i32, valor: impl Into<String>) {
        definir_variavel(&mut self.variaveis, codigo, valor.into());
    }

    /// Tira a variável.
    pub fn remover(&mut self, codigo: i32) {
        remover_variavel(&mut self.variaveis, codigo);
    }
}

/// Bloco (BLOCK) com as entidades dele.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bloco {
    pub nome: String,
    /// Descrição do bloco (grupo 4 do BLOCK); vazia se não tem.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub descricao: String,
    pub ponto_base: Vetor3D,
    /// Bloco anônimo (flag 1 do DXF, como os `*D` das cotas).
    pub anonimo: bool,
    pub entidades: Vec<Entidade2D>,
}

impl Bloco {
    pub fn novo(nome: impl Into<String>) -> Self {
        let nome = nome.into();
        Bloco {
            anonimo: nome.starts_with('*'),
            nome,
            descricao: String::new(),
            ponto_base: Vetor3D::default(),
            entidades: Vec::new(),
        }
    }

    /// O bloco tem definição de atributo?
    pub fn tem_atributos(&self) -> bool {
        self.entidades
            .iter()
            .any(|e| matches!(e.forma, Forma2D::DefinicaoAtributo(_)))
    }
}

/// Folha (LAYOUT) com as entidades do espaço do papel dela (as janelas entre elas).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Folha {
    pub nome: String,
    /// Grupo 71: posição da aba.
    pub ordem: i32,
    pub entidades: Vec<Entidade2D>,
    /// Grupos do LAYOUT (impressão e limites) como vieram, sem handles nem dados estendidos.
    /// Na gravação, o nome e a ordem acima valem no lugar dos grupos 1 e 71 do AcDbLayout.
    pub grupos: Vec<GrupoDxf>,
}

impl Folha {
    pub fn nova(nome: impl Into<String>) -> Self {
        Folha {
            nome: nome.into(),
            ordem: 0,
            entidades: Vec::new(),
            grupos: Vec::new(),
        }
    }

    /// A janela de número 1 (a da própria folha), se houver.
    pub fn janela_da_folha(&self) -> Option<&Janela> {
        self.entidades.iter().find_map(|e| match &e.forma {
            Forma2D::Janela(j) if j.numero == 1 => Some(j),
            _ => None,
        })
    }
}

/// O documento do desenho 2D: tabelas (camadas, tipos de linha, estilos, blocos), o modelo e
/// as folhas do papel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Documento2D {
    /// `$INSUNITS`: 0 sem unidade, 4 mm, 6 m.
    pub unidade: i32,
    /// `$LTSCALE`: escala dos tipos de linha.
    pub escala_tipos_linha: f64,
    pub camadas: Vec<Camada>,
    pub tipos_linha: Vec<TipoLinha>,
    pub estilos_texto: Vec<EstiloTexto>,
    pub estilos_cota: Vec<EstiloCota>,
    pub blocos: Vec<Bloco>,
    /// Entidades do espaço do modelo.
    pub modelo: Vec<Entidade2D>,
    /// Folhas do espaço do papel, na ordem das abas. Vazia: o arquivo é gravado com a
    /// `Layout1` padrão.
    pub folhas: Vec<Folha>,
    /// Índice em `folhas` da folha que estava aberta no arquivo (o `*Paper_Space`).
    pub folha_ativa: Option<usize>,
    /// O arquivo lido trouxe cota associativa (objeto DIMASSOC). Com ela, a edição só leva as
    /// cotas pelas ligações; sem ela, vale a regra por posição.
    pub tem_associacao: bool,
    /// Versão do DXF lido (ex.: `AC1032`). Vazio em documento novo.
    pub versao_lida: String,
    /// Texto opaco que veio do campo `conteudo` do desenho 2D nas versões 1 e 2 do formato
    /// (reservado, sem estrutura nenhuma), guardado ao converter para a versão 3 para não
    /// perder dado. Só existe em documento convertido de arquivo antigo e só aparece no JSON
    /// quando existe; o programa não o interpreta nem o altera.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legado_texto: Option<String>,
    /// A camada atual (`$CLAYER`): onde o programa põe as entidades novas, e a única que não se
    /// congela nem se apaga. `None` = a camada `0`. Só aparece no JSON quando existe, então
    /// documento sem ela continua igual ao do formato v3 de antes (decisão "manter v3"). O leitor
    /// e o gravador de DXF leem e gravam o `$CLAYER` (a atual que não é a `0`, existe e não está
    /// congelada); com isso a `0` congelada pela edição (C5) sobrevive ao arquivo. Ver o
    /// rastreio ("Correções da revisão do PR 34", M2).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "camada_atual_sem_zero"
    )]
    pub camada_atual: Option<String>,
}

/// Lê a camada atual: a `0` é o padrão e se guarda como `None` (o mesmo estado com um valor só).
fn camada_atual_sem_zero<'de, D: serde::Deserializer<'de>>(
    leitor: D,
) -> Result<Option<String>, D::Error> {
    let lido = Option::<String>::deserialize(leitor)?;
    Ok(lido.filter(|nome| !mesmo_nome(nome, "0")))
}

impl Default for Documento2D {
    /// Documento novo: camada `0`, tipo de linha `Continuous`, estilo de texto `Standard` e
    /// estilo de cota `Standard` (do programa), em mm.
    fn default() -> Self {
        let mut continuo = TipoLinha::novo("Continuous");
        continuo.descricao = "Solid line".into();
        Documento2D {
            unidade: 4,
            escala_tipos_linha: 1.0,
            camadas: vec![Camada::nova("0")],
            tipos_linha: vec![continuo],
            estilos_texto: vec![EstiloTexto::novo("Standard")],
            estilos_cota: vec![EstiloCota::padrao("Standard")],
            blocos: Vec::new(),
            modelo: Vec::new(),
            folhas: Vec::new(),
            folha_ativa: None,
            tem_associacao: false,
            versao_lida: String::new(),
            legado_texto: None,
            camada_atual: None,
        }
    }
}

impl Documento2D {
    /// Documento novo (o mesmo que [`Default`]).
    pub fn novo() -> Self {
        Self::default()
    }

    /// O nome da camada atual: [`Documento2D::camada_atual`], ou `0` se não foi escolhida.
    pub fn nome_da_camada_atual(&self) -> &str {
        self.camada_atual.as_deref().unwrap_or("0")
    }

    /// A camada com o nome (sem diferença de maiúsculas).
    pub fn camada(&self, nome: &str) -> Option<&Camada> {
        self.camadas.iter().find(|c| mesmo_nome(&c.nome, nome))
    }

    pub fn camada_mut(&mut self, nome: &str) -> Option<&mut Camada> {
        self.camadas.iter_mut().find(|c| mesmo_nome(&c.nome, nome))
    }

    pub fn tipo_linha(&self, nome: &str) -> Option<&TipoLinha> {
        self.tipos_linha.iter().find(|t| mesmo_nome(&t.nome, nome))
    }

    pub fn estilo_texto(&self, nome: &str) -> Option<&EstiloTexto> {
        self.estilos_texto
            .iter()
            .find(|e| mesmo_nome(&e.nome, nome))
    }

    pub fn bloco(&self, nome: &str) -> Option<&Bloco> {
        self.blocos.iter().find(|b| mesmo_nome(&b.nome, nome))
    }

    pub fn bloco_mut(&mut self, nome: &str) -> Option<&mut Bloco> {
        self.blocos.iter_mut().find(|b| mesmo_nome(&b.nome, nome))
    }

    pub fn estilo_cota(&self, nome: &str) -> Option<&EstiloCota> {
        self.estilos_cota.iter().find(|e| mesmo_nome(&e.nome, nome))
    }

    pub fn estilo_cota_mut(&mut self, nome: &str) -> Option<&mut EstiloCota> {
        self.estilos_cota
            .iter_mut()
            .find(|e| mesmo_nome(&e.nome, nome))
    }

    /// A camada com esse nome, criando se não existir.
    pub fn garantir_camada(&mut self, nome: &str) -> &mut Camada {
        let posicao = match self.camadas.iter().position(|c| mesmo_nome(&c.nome, nome)) {
            Some(p) => p,
            None => {
                self.camadas.push(Camada::nova(nome));
                self.camadas.len() - 1
            }
        };
        &mut self.camadas[posicao]
    }

    /// Todas as listas de entidades do documento: o modelo, cada bloco e cada folha.
    pub fn listas(&self) -> impl Iterator<Item = &[Entidade2D]> {
        std::iter::once(self.modelo.as_slice())
            .chain(self.blocos.iter().map(|b| b.entidades.as_slice()))
            .chain(self.folhas.iter().map(|f| f.entidades.as_slice()))
    }

    /// O primeiro número não finito dos campos soltos (`escala_tipos_linha`, `unidade`).
    pub(crate) fn escalar_invalido(&self) -> Option<String> {
        let numeros = [
            ("escala_tipos_linha", self.escala_tipos_linha),
            ("unidade", f64::from(self.unidade)),
        ];
        numeros
            .into_iter()
            .find(|(_, v)| !v.is_finite())
            .map(|(nome, _)| nome.to_owned())
    }

    /// O primeiro tipo de linha com número não finito.
    pub(crate) fn tipo_linha_invalido(&self) -> Option<String> {
        let i = self
            .tipos_linha
            .iter()
            .position(|t| t.elementos.iter().any(|e| !e.is_finite()))?;
        Some(format!("tipos_linha[{i}]"))
    }

    /// O primeiro estilo de texto com número não finito.
    pub(crate) fn estilo_texto_invalido(&self) -> Option<String> {
        let i = self.estilos_texto.iter().position(|e| {
            [e.altura, e.fator_largura, e.inclinacao, e.ultima_altura]
                .iter()
                .any(|v| !v.is_finite())
        })?;
        Some(format!("estilos_texto[{i}]"))
    }

    /// Caminho (para mensagens) do primeiro número não finito (NaN ou infinito) do documento,
    /// que não cabe no JSON. `None` se todos são finitos.
    pub fn primeiro_numero_invalido(&self) -> Option<String> {
        if let Some(c) = self.escalar_invalido() {
            return Some(c);
        }
        if let Some(c) = self.tipo_linha_invalido() {
            return Some(c);
        }
        if let Some(c) = self.estilo_texto_invalido() {
            return Some(c);
        }
        for (i, b) in self.blocos.iter().enumerate() {
            if !b.ponto_base.finito() {
                return Some(format!("blocos[{i}].ponto_base"));
            }
            if let Some(j) = b.entidades.iter().position(|e| e.finito().is_some()) {
                return Some(format!("blocos[{i}].entidades[{j}]"));
            }
        }
        if let Some(j) = self.modelo.iter().position(|e| e.finito().is_some()) {
            return Some(format!("modelo[{j}]"));
        }
        for (i, f) in self.folhas.iter().enumerate() {
            if let Some(j) = f.entidades.iter().position(|e| e.finito().is_some()) {
                return Some(format!("folhas[{i}].entidades[{j}]"));
            }
        }
        None
    }
}
