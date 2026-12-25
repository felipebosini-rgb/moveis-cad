//! As pranchas em DXF (etapa 6D): cada prancha vira um **layout** (folha do espaço do papel) com o
//! tamanho do papel e as vistas nas **janelas** (VIEWPORT) apontando para o espaço do modelo.
//!
//! ```
//! use cad2d::saida::dxf::{OpcoesDoDxf, gerar_dxf_das_pranchas};
//! use modelo::{FormatoDaPrancha, Prancha, Projeto};
//!
//! // Um projeto com uma prancha A3 vazia (sem vistas): sai um layout só com a moldura e o carimbo.
//! let mut projeto = Projeto::novo("Casa");
//! let (id, _) = projeto
//!     .transacao("prancha", |tx| {
//!         let id = tx.criar_prancha(Prancha::nova("Planta", 1, FormatoDaPrancha::A3_PAISAGEM))?;
//!         tx.garantir_desenho_da_prancha(id)?;
//!         Ok(id)
//!     })
//!     .unwrap();
//! let opcoes = OpcoesDoDxf {
//!     hoje: "2026-12-07".into(),
//!     ..OpcoesDoDxf::default()
//! };
//! let saida = gerar_dxf_das_pranchas(&projeto, &[id], &opcoes).unwrap();
//! assert!(saida.bytes.starts_with(b"  0\r\nSECTION"));
//! assert_eq!(saida.layouts[0].nome, "1 - Planta");
//! ```
//!
//! # O que sai
//!
//! [`gerar_dxf_das_pranchas`] monta ([`montar_documento_das_pranchas`]) um [`Documento2D`]
//! composto e o grava com o gravador de DXF (R2000, ANSI_1252) que já existe: não usa o sistema de
//! arquivos e compila para `wasm32`. A **mesma entrada dá os mesmos bytes** (os handles saem em ordem;
//! nenhuma ordem de `HashMap` chega ao arquivo; a data é a que quem chama informa em
//! [`OpcoesDoDxf::hoje`]).
//!
//! ## Espaço do modelo: uma vaga por vista
//!
//! Cada **vista distinta** usada pelas pranchas pedidas entra **uma vez** (as linhas geradas do
//! modelo atual e, por cima, o desenho livre da vista, em mm do modelo, com as cotas ligadas
//! religadas ao modelo como a exibição faz), deslocada para uma *vaga* própria: as vagas ficam lado a
//! lado, da esquerda para a direita, **na ordem das pranchas** (a ordem em que foram pedidas) e das
//! janelas na folha; o canto inferior esquerdo de cada vaga vai para `y = 0`. A folga entre duas
//! vagas é `max(2000 mm, 20% da maior largura)` e cresce o que for preciso para que a janela de uma
//! vista **não enxergue** a vizinha (a janela maior que a vista mostra o que há em volta dela; o
//! aumento é limitado a 1 000 000 mm e, passando disso, há um aviso). A mesma vista em várias janelas
//! (da mesma prancha ou de outras) é **uma cópia só** no modelo e várias janelas. A janela **sem vista**
//! (mostra o modelo do próprio desenho da prancha, como antes da 6A) faz o desenho da prancha ganhar
//! uma vaga. Vista apagada ou indisponível: a janela sai **desligada** (nada a mostrar), com aviso.
//!
//! ## Nomes que se repetem entre as vistas
//!
//! Ver [`fusao`]: o estilo de cota `AX-COTA` de cada vista (com `DIMSCALE` = denominador) é renomeado
//! por escala (`AX-COTA-1-50`, `AX-COTA-1-25`) e cada cota aponta para o dela; blocos anônimos e blocos
//! de mesmo nome e conteúdo diferente ganham nome único; camada, tipo de linha e estilo de texto de
//! mesmo nome e mesma definição viram um só e, de definição diferente, vale o primeiro, **com aviso**.
//!
//! ## Tracejado
//!
//! Cada vista usa `$LTSCALE` = denominador (os tipos de linha vêm em mm de papel). O composto usa
//! `$LTSCALE = 1` e `$PSLTSCALE = 1` (o padrão do AutoCAD: o tracejado dos objetos do modelo vale em mm
//! **de papel**, qualquer que seja a escala da janela), então um traço de 3 mm sai com 3 mm no papel,
//! como no PDF. A escala de tipo de linha **da entidade** não muda para as vistas (ela multiplica dos
//! dois lados do mesmo jeito). Para o desenho da prancha em modelo (janela sem vista), o `$LTSCALE`
//! do desenho e a escala da janela entram na escala de tipo de cada entidade (`LTSCALE x escala da
//! janela`), e o do papel (`$LTSCALE` do desenho da prancha) na das entidades do papel, para dar o
//! mesmo resultado. Janelas sem vista de escalas diferentes sobre o mesmo desenho valem a da primeira, com aviso.
//!
//! ## Espaço do papel de cada layout
//!
//! O desenho livre da prancha; a moldura (`AX-PAPEL` e `AX-MOLDURA`); os títulos das janelas
//! (`AX-TITULO-VISTA`, texto); as janelas, numa camada que **não imprime** (`AX-JANELA`, a borda é só
//! enquadramento, como no PDF); e o **carimbo como INSERT de bloco com ATTRIB**, para editar no AutoCAD
//! com ATTEDIT. O carimbo padrão é o bloco `AX-CARIMBO-PADRAO` (com ATTDEF), da mesma geometria do
//! carimbo do PDF; os valores que encolhem ou são cortados com `...` no PDF saem **assim** no atributo
//! (o texto do atributo já é o cortado: quem edita com ATTEDIT parte dele). O carimbo de bloco é o
//! INSERT do bloco da empresa. Os valores dos campos automáticos usam a data de hoje que quem chama passa.
//!
//! ## A janela (VIEWPORT)
//!
//! Centro e tamanho no papel; **centro da vista = o da janela + a vaga** (o `centro_vista` da janela
//! já é o ponto girado: o deslocamento entra girado pelo giro da janela); a **altura da vista é a
//! altura da janela vezes o denominador da vista** (a escala da vista manda; a `altura_vista` gravada na
//! janela é ignorada, como na exibição); giro; camadas congeladas na janela; contorno de recorte;
//! o bit 16384 (trava) quando a janela é travada.
//!
//! ## Layout
//!
//! Nome `número - nome` sem os caracteres que o AutoCAD recusa (`<>/\":;?*|=,` e a crase), único e
//! de até 255 caracteres; papel do tamanho da folha, em mm, escala de plotagem 1:1, área de plotagem =
//! informação do layout (sem margem não imprimível: quem imprime tem a sua).
//! **Desenho da prancha que não está em mm** não é exportado (aviso): o papel é em mm.

pub mod folha;
pub mod fusao;

use std::collections::{HashMap, HashSet};
use std::fmt;

use modelo::{DefinicaoDeVista, Documento2D, Entidade2D, Forma2D, Id, Janela, Prancha, Projeto};

use crate::documento::limites;
use crate::dxf::{ErroDxf, Gravacao};
use crate::prancha::carimbo::desenhar_para_dxf;
use crate::prancha::titulos::{TituloDeJanela, desenhar as desenhar_titulos};
use crate::prancha::{MAX_AVISOS_POR_VISTA, e_mais_avisos, gerar_vista_para_saida};
use crate::vistas::LimitesDaVista;
use fusao::{Contexto, Fusao};

/// Folga mínima entre duas vagas do espaço do modelo, em mm.
pub const FOLGA_MINIMA_ENTRE_VAGAS_MM: f64 = 2_000.0;

/// A folga cresce, no máximo, até este valor, em mm (a janela que enxerga mais que isso tem aviso).
pub const FOLGA_MAXIMA_ENTRE_VAGAS_MM: f64 = 1_000_000.0;

/// O nome da camada das janelas, que não imprime.
pub const CAMADA_DAS_JANELAS: &str = "AX-JANELA";

/// As opções do DXF da prancha.
#[derive(Clone, Debug)]
pub struct OpcoesDoDxf {
    /// A data de hoje (`AAAA-MM-DD`) para o campo "data" do carimbo quando ele não tem data de
    /// emissão. Vazia: o campo fica vazio.
    pub hoje: String,
    /// Os tetos de geração de cada vista.
    pub limites_das_vistas: LimitesDaVista,
    /// Escreve embaixo de cada janela de vista o nome da vista e a escala (como o PDF).
    pub titulos_das_janelas: bool,
}

impl Default for OpcoesDoDxf {
    fn default() -> Self {
        OpcoesDoDxf {
            hoje: String::new(),
            limites_das_vistas: LimitesDaVista::default(),
            titulos_das_janelas: true,
        }
    }
}

/// Um aviso do DXF da prancha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvisoDoDxf {
    /// A prancha a que o aviso se refere, se for de uma só.
    pub prancha: Option<Id<Prancha>>,
    pub mensagem: String,
}

/// Um layout do DXF: qual prancha e com que nome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutDoDxf {
    pub prancha: Id<Prancha>,
    pub nome: String,
}

/// O documento composto das pranchas, antes de gravar.
#[derive(Clone, Debug)]
pub struct DocumentoDasPranchas {
    pub documento: Documento2D,
    /// Um layout por prancha exportada, na ordem das folhas do documento.
    pub layouts: Vec<LayoutDoDxf>,
    pub avisos: Vec<AvisoDoDxf>,
}

/// O DXF gravado.
#[derive(Clone, Debug)]
pub struct SaidaDoDxf {
    pub bytes: Vec<u8>,
    pub layouts: Vec<LayoutDoDxf>,
    /// Os avisos da montagem e da gravação.
    pub avisos: Vec<AvisoDoDxf>,
}

/// Por que o DXF não foi gerado.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErroDoDxf {
    /// Nenhuma prancha para exportar (lista vazia, ou nenhuma existe, ou nenhuma está em mm).
    SemPranchas,
    /// A gravação do DXF recusou o documento.
    Dxf(ErroDxf),
}

impl fmt::Display for ErroDoDxf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDoDxf::SemPranchas => f.write_str("Não há prancha para exportar em DXF."),
            ErroDoDxf::Dxf(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ErroDoDxf {}

/// Monta o documento composto das pranchas `pranchas` (na ordem dada; as repetidas e as que não
/// existem são ignoradas) e grava o DXF. Ver o módulo.
///
/// # Erros
///
/// [`ErroDoDxf::SemPranchas`] e a recusa da gravação ([`ErroDoDxf::Dxf`], por exemplo coordenada que
/// não é um número).
pub fn gerar_dxf_das_pranchas(
    projeto: &Projeto,
    pranchas: &[Id<Prancha>],
    opcoes: &OpcoesDoDxf,
) -> Result<SaidaDoDxf, ErroDoDxf> {
    let montado = montar_documento_das_pranchas(projeto, pranchas, opcoes)?;
    let Gravacao { bytes, avisos } =
        crate::cotas::gravar_dxf_com_cotas(&montado.documento).map_err(ErroDoDxf::Dxf)?;
    let mut todos = montado.avisos;
    todos.extend(avisos.into_iter().map(|mensagem| AvisoDoDxf {
        prancha: None,
        mensagem,
    }));
    Ok(SaidaDoDxf {
        bytes,
        layouts: montado.layouts,
        avisos: todos,
    })
}

// ---------------------------------------------------------------------------------------
// O plano
// ---------------------------------------------------------------------------------------

/// Uma vaga do espaço do modelo: as linhas de uma vista (ou o modelo de um desenho de prancha).
struct Vaga {
    rotulo: String,
    gerada: Documento2D,
    livre: Option<Documento2D>,
    /// O denominador da vista; `None` no modelo do desenho da prancha.
    denominador: Option<u32>,
    /// Só no modelo do desenho da prancha: a escala (papel/modelo) da primeira janela.
    escala_do_modelo: Option<f64>,
    caixa: Option<[f64; 4]>,
    ext_esquerda: f64,
    ext_direita: f64,
    deslocamento: (f64, f64),
}

enum Destino {
    /// A janela da própria folha (número 1).
    Propria,
    /// Mostra a vaga de índice dado.
    Vaga(usize),
    /// Não há o que mostrar: sai desligada.
    Indisponivel,
}

struct PlanoDaPrancha<'a> {
    id: Id<Prancha>,
    prancha: &'a Prancha,
    desenho: Documento2D,
    folha: modelo::Folha,
    janelas: Vec<(Id<Entidade2D>, Janela, Destino)>,
}

fn caixa_do_documento(d: &Documento2D) -> Option<[f64; 4]> {
    let c = limites(d)?;
    let v = [c.min.x, c.min.y, c.max.x, c.max.y];
    v.iter().all(|x| x.is_finite()).then_some(v)
}

fn uniao(a: Option<[f64; 4]>, b: Option<[f64; 4]>) -> Option<[f64; 4]> {
    match (a, b) {
        (Some(a), Some(b)) => Some([
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]),
        (a, None) => a,
        (None, b) => b,
    }
}

fn avisar(avisos: &mut Vec<AvisoDoDxf>, prancha: Option<Id<Prancha>>, mensagem: String) {
    if !avisos
        .iter()
        .any(|a| a.prancha == prancha && a.mensagem == mensagem)
    {
        avisos.push(AvisoDoDxf { prancha, mensagem });
    }
}

fn mm_do_desenho_valido(d: &Documento2D) -> bool {
    d.unidade == 4 || d.unidade == 0
}

/// O fator de `$LTSCALE` de um desenho: o dele, se vale (positivo e finito); senão 1.
fn ltscale_valido(d: &Documento2D) -> f64 {
    let l = d.escala_tipos_linha;
    if l > 0.0 && l.is_finite() { l } else { 1.0 }
}

/// A janela, em mm, se estende no modelo da vaga até onde (a partir da caixa dela)? Soma a
/// extensão do que ela enxerga além da caixa (esquerda e direita), em mm do modelo.
fn estender(vaga: &mut Vaga, j: &Janela, mm_por_papel: f64) {
    // Vista sem nada desenhado: a vaga é o ponto `(0, 0)` (onde a colocação a põe), para a
    // extensão da janela entrar na folga como nas outras vagas e ela não enxergar a vizinha.
    let [x0, _y0, x1, _y1] = vaga.caixa.unwrap_or([0.0; 4]);
    let (hl, ha) = (
        j.largura / 2.0 * mm_por_papel,
        j.altura / 2.0 * mm_por_papel,
    );
    let r = hl.hypot(ha);
    // O ponto do modelo que está no meio da janela: alvo + R(-giro) · centro_vista.
    let (si, co) = j.giro.to_radians().sin_cos();
    let cx = j.alvo.x + co * j.centro_vista.x + si * j.centro_vista.y;
    if !(r.is_finite() && cx.is_finite()) {
        return;
    }
    vaga.ext_esquerda = vaga.ext_esquerda.max((x0 - (cx - r)).max(0.0));
    vaga.ext_direita = vaga.ext_direita.max(((cx + r) - x1).max(0.0));
}

/// Monta o documento composto (sem gravar). Ver o módulo.
pub fn montar_documento_das_pranchas(
    projeto: &Projeto,
    pranchas: &[Id<Prancha>],
    opcoes: &OpcoesDoDxf,
) -> Result<DocumentoDasPranchas, ErroDoDxf> {
    let mut avisos: Vec<AvisoDoDxf> = Vec::new();
    let mut vagas: Vec<Vaga> = Vec::new();
    let mut planos: Vec<PlanoDaPrancha<'_>> = Vec::new();
    let mut das_vistas: HashMap<Id<DefinicaoDeVista>, Result<usize, String>> = HashMap::new();
    let mut vistas_avisadas: HashSet<Id<DefinicaoDeVista>> = HashSet::new();
    let mut vistos: HashSet<Id<Prancha>> = HashSet::new();

    for &id in pranchas {
        if !vistos.insert(id) {
            continue;
        }
        let Some(prancha) = projeto.obter(id) else {
            continue;
        };
        let (desenho, sem_desenho) = match projeto.vista().desenho_da_prancha(id) {
            Some((_, d)) => (d.documento.clone(), false),
            None => (prancha.documento_inicial(), true),
        };
        let rotulo_da_prancha = format!("Prancha «{}»", prancha.nome);
        if sem_desenho {
            avisar(
                &mut avisos,
                Some(id),
                format!(
                    "{rotulo_da_prancha}: ainda não tem desenho; saiu só com a moldura e o carimbo."
                ),
            );
        }
        if !mm_do_desenho_valido(&desenho) {
            avisar(
                &mut avisos,
                Some(id),
                format!(
                    "{rotulo_da_prancha}: o desenho não está em milímetros; a prancha não foi \
                     exportada."
                ),
            );
            continue;
        }
        let folha = match desenho
            .folha_ativa
            .and_then(|i| desenho.folhas.get(i))
            .or_else(|| desenho.folhas.first())
        {
            Some(f) => f.clone(),
            None => modelo::Folha::nova(prancha.nome.clone()),
        };
        let (papel_l, papel_a) = prancha.formato.dimensoes();
        let mut janelas = Vec::new();
        let mut vaga_do_modelo: Option<usize> = None;
        for e in &folha.entidades {
            let Forma2D::Janela(j) = &e.forma else {
                continue;
            };
            let destino = if j.numero == 1 {
                Destino::Propria
            } else {
                if !(j.centro.x - j.largura / 2.0 >= -1e-6
                    && j.centro.y - j.altura / 2.0 >= -1e-6
                    && j.centro.x + j.largura / 2.0 <= papel_l + 1e-6
                    && j.centro.y + j.altura / 2.0 <= papel_a + 1e-6)
                {
                    avisar(
                        &mut avisos,
                        Some(id),
                        format!(
                            "{rotulo_da_prancha}: a janela {} passa da borda da folha \
                             ({papel_l:.0} x {papel_a:.0} mm); o que sai do papel não é impresso.",
                            j.numero
                        ),
                    );
                }
                match j.vista {
                    Some(v) => {
                        if let std::collections::hash_map::Entry::Vacant(livre) =
                            das_vistas.entry(v)
                        {
                            let (vista, docs) =
                                gerar_vista_para_saida(projeto, v, opcoes.limites_das_vistas);
                            let r = match (&vista.estado, &vista.definicao) {
                                (crate::prancha::EstadoDaVista::Pronta, Some(def)) => {
                                    let nome = def.nome.clone();
                                    if vistas_avisadas.insert(v) {
                                        for a in vista.avisos.iter().take(MAX_AVISOS_POR_VISTA) {
                                            avisar(
                                                &mut avisos,
                                                None,
                                                format!("Vista «{nome}»: {}", a.mensagem),
                                            );
                                        }
                                        if vista.avisos.len() > MAX_AVISOS_POR_VISTA {
                                            avisar(
                                                &mut avisos,
                                                None,
                                                format!(
                                                    "Vista «{nome}»: {}",
                                                    e_mais_avisos(
                                                        vista.avisos.len() - MAX_AVISOS_POR_VISTA
                                                    )
                                                ),
                                            );
                                        }
                                    }
                                    let caixa = uniao(
                                        caixa_do_documento(&docs.gerada),
                                        docs.livre.as_ref().and_then(caixa_do_documento),
                                    );
                                    vagas.push(Vaga {
                                        rotulo: format!("a vista «{nome}»"),
                                        gerada: docs.gerada,
                                        livre: docs.livre,
                                        denominador: Some(def.escala.denominador()),
                                        escala_do_modelo: None,
                                        caixa,
                                        ext_esquerda: 0.0,
                                        ext_direita: 0.0,
                                        deslocamento: (0.0, 0.0),
                                    });
                                    Ok(vagas.len() - 1)
                                }
                                (crate::prancha::EstadoDaVista::Indisponivel(m), _) => {
                                    Err(m.clone())
                                }
                                (_, None) => Err("A vista não existe (foi apagada).".to_owned()),
                            };
                            livre.insert(r);
                        }
                        match &das_vistas[&v] {
                            Ok(i) => {
                                let m = f64::from(vagas[*i].denominador.unwrap_or(1));
                                estender(&mut vagas[*i], j, m);
                                Destino::Vaga(*i)
                            }
                            Err(motivo) => {
                                avisar(
                                    &mut avisos,
                                    Some(id),
                                    format!(
                                        "{rotulo_da_prancha}: janela {}: {motivo} A janela saiu \
                                         desligada.",
                                        j.numero
                                    ),
                                );
                                Destino::Indisponivel
                            }
                        }
                    }
                    None => {
                        // O modelo do próprio desenho da prancha.
                        let i = match vaga_do_modelo {
                            Some(i) => i,
                            None => {
                                let mut gerada = desenho.clone();
                                gerada.folhas.clear();
                                gerada.folha_ativa = None;
                                let caixa = caixa_do_documento(&gerada);
                                vagas.push(Vaga {
                                    rotulo: format!("o modelo da prancha «{}»", prancha.nome),
                                    gerada,
                                    livre: None,
                                    denominador: None,
                                    escala_do_modelo: None,
                                    caixa,
                                    ext_esquerda: 0.0,
                                    ext_direita: 0.0,
                                    deslocamento: (0.0, 0.0),
                                });
                                vaga_do_modelo = Some(vagas.len() - 1);
                                vagas.len() - 1
                            }
                        };
                        let s = j.escala();
                        if s > 0.0 && s.is_finite() {
                            match vagas[i].escala_do_modelo {
                                None => vagas[i].escala_do_modelo = Some(s),
                                Some(antes) if (antes - s).abs() > antes * 1e-3 => avisar(
                                    &mut avisos,
                                    Some(id),
                                    format!(
                                        "{rotulo_da_prancha}: janelas sem vista de escalas \
                                         diferentes sobre o mesmo desenho; o tracejado das linhas \
                                         do desenho vale a escala da primeira."
                                    ),
                                ),
                                _ => {}
                            }
                            estender(&mut vagas[i], j, 1.0 / s);
                        }
                        Destino::Vaga(i)
                    }
                }
            };
            janelas.push((e.id, j.clone(), destino));
        }
        planos.push(PlanoDaPrancha {
            id,
            prancha,
            desenho,
            folha,
            janelas,
        });
    }
    if planos.is_empty() {
        return Err(ErroDoDxf::SemPranchas);
    }

    // As vagas, lado a lado.
    let maior_largura = vagas
        .iter()
        .filter_map(|v| v.caixa.map(|c| c[2] - c[0]))
        .fold(0.0_f64, f64::max);
    let folga_base = FOLGA_MINIMA_ENTRE_VAGAS_MM.max(0.2 * maior_largura);
    let mut cursor = 0.0;
    let mut anterior_dir = 0.0;
    for (k, v) in vagas.iter_mut().enumerate() {
        let esq = v.ext_esquerda.min(FOLGA_MAXIMA_ENTRE_VAGAS_MM);
        if k > 0 {
            cursor += folga_base.max(anterior_dir + esq);
        }
        if v.ext_esquerda > FOLGA_MAXIMA_ENTRE_VAGAS_MM
            || v.ext_direita > FOLGA_MAXIMA_ENTRE_VAGAS_MM
        {
            avisar(
                &mut avisos,
                None,
                format!(
                    "A janela sobre {} enxerga muito além dele no modelo: pode aparecer parte de \
                     outra vista.",
                    v.rotulo
                ),
            );
        }
        let (min_x, min_y, largura) = match v.caixa {
            Some(c) => (c[0], c[1], c[2] - c[0]),
            None => (0.0, 0.0, 0.0),
        };
        v.deslocamento = (cursor - min_x, -min_y);
        cursor += largura;
        anterior_dir = v.ext_direita.min(FOLGA_MAXIMA_ENTRE_VAGAS_MM);
    }

    // O composto.
    let mut fusao = Fusao::nova();
    let mut camada_das_janelas = modelo::Camada::nova(CAMADA_DAS_JANELAS);
    camada_das_janelas.imprime = false;
    fusao.doc.camadas.push(camada_das_janelas);

    for v in &vagas {
        let fator_do_tipo = match (v.denominador, v.escala_do_modelo) {
            // O desenho da prancha em modelo: o `$LTSCALE` dele e a escala da janela.
            (None, s) => ltscale_valido(&v.gerada) * s.unwrap_or(1.0),
            // As vistas: o `$LTSCALE` é o denominador e a janela divide por ele (ver o módulo).
            (Some(_), _) => 1.0,
        };
        let ctx = Contexto {
            rotulo: &v.rotulo,
            deslocamento: v.deslocamento,
            fator_do_tipo: if fator_do_tipo.is_finite() && fator_do_tipo > 0.0 {
                fator_do_tipo
            } else {
                1.0
            },
            denominador: v.denominador,
        };
        let lista = fusao.incorporar(&v.gerada, v.gerada.modelo.clone(), &ctx);
        fusao.doc.modelo.extend(lista);
        if let Some(livre) = &v.livre {
            let lista = fusao.incorporar(livre, livre.modelo.clone(), &ctx);
            fusao.doc.modelo.extend(lista);
        }
    }

    // As folhas.
    let mut nomes_usados: HashSet<String> = HashSet::new();
    let mut layouts: Vec<LayoutDoDxf> = Vec::new();
    for (indice, plano) in planos.iter().enumerate() {
        let prancha = plano.prancha;
        let (papel_l, papel_a) = prancha.formato.dimensoes();
        let nome = folha::nome_do_layout(prancha.numero, &prancha.nome, &mut nomes_usados);
        let rotulo = format!("a prancha «{}»", prancha.nome);

        // As janelas (com o que a vista pede) e o que é desenho do papel.
        let contornos: HashSet<Id<Entidade2D>> = plano
            .janelas
            .iter()
            .filter_map(|(_, j, _)| j.contorno)
            .collect();
        let mut numeros_usados: HashSet<i32> = HashSet::new();
        let mut lista: Vec<Entidade2D> = Vec::new();
        let mut titulos: Vec<TituloDeJanela> = Vec::new();
        let tem_propria = plano
            .janelas
            .iter()
            .any(|(_, _, d)| matches!(d, Destino::Propria));
        if !tem_propria {
            let mut e = Entidade2D::nova(Forma2D::Janela(folha::janela_da_folha(papel_l, papel_a)));
            e.comuns.camada = CAMADA_DAS_JANELAS.to_owned();
            lista.push(e);
            numeros_usados.insert(1);
        }
        for (id_janela, j, destino) in &plano.janelas {
            let mut n = j.clone();
            n.vista = None;
            let mut desenhada = false;
            match destino {
                Destino::Propria => {}
                Destino::Vaga(i) => {
                    let v = &vagas[*i];
                    n.centro_vista =
                        folha::centro_da_vista_deslocada(j, v.deslocamento.0, v.deslocamento.1);
                    if let Some(d) = v.denominador {
                        n.altura_vista = j.altura * f64::from(d);
                        desenhada = j.estado != 0;
                    }
                }
                Destino::Indisponivel => {
                    n.estado = 0;
                    if n.altura_vista.is_nan() || n.altura_vista <= 0.0 {
                        n.altura_vista = n.altura.max(1.0);
                    }
                }
            }
            if !matches!(destino, Destino::Propria) {
                while !numeros_usados.insert(n.numero) || n.numero < 2 {
                    n.numero = n.numero.max(1) + 1;
                }
            } else {
                numeros_usados.insert(n.numero);
            }
            // O quadro (1:1) não leva título embaixo, como na prancha: ele já tem o nome na primeira linha.
            let quadro = j
                .vista
                .and_then(|v| projeto.obter(v))
                .is_some_and(|d| d.tipo.e_quadro_de_marcenaria());
            if desenhada && !quadro && opcoes.titulos_das_janelas {
                let nome_da_vista = j
                    .vista
                    .and_then(|v| projeto.obter(v))
                    .map(|d| {
                        if d.nome.trim().is_empty() {
                            d.tipo.rotulo().to_owned()
                        } else {
                            d.nome.clone()
                        }
                    })
                    .unwrap_or_default();
                if let Destino::Vaga(i) = destino
                    && let Some(den) = vagas[*i].denominador
                {
                    titulos.push(TituloDeJanela {
                        centro_x: j.centro.x,
                        y_baixo: j.centro.y - j.altura / 2.0,
                        largura: j.largura,
                        altura: j.altura,
                        nome: nome_da_vista,
                        escala: format!("ESC. 1:{den}"),
                    });
                }
            }
            let mut e = Entidade2D::nova(Forma2D::Janela(n));
            e.id = *id_janela;
            e.comuns.camada = CAMADA_DAS_JANELAS.to_owned();
            lista.push(e);
        }
        // O desenho livre do papel, menos as janelas; o contorno de recorte é da camada das janelas.
        for e in &plano.folha.entidades {
            if matches!(e.forma, Forma2D::Janela(_)) {
                continue;
            }
            let mut e = e.clone();
            if contornos.contains(&e.id) {
                e.comuns.camada = CAMADA_DAS_JANELAS.to_owned();
            }
            lista.push(e);
        }
        let ctx_papel = Contexto {
            rotulo: &rotulo,
            deslocamento: (0.0, 0.0),
            fator_do_tipo: ltscale_valido(&plano.desenho),
            denominador: None,
        };
        let mut entidades = fusao.incorporar(&plano.desenho, lista, &ctx_papel);

        // A moldura, os títulos e o carimbo (por cima, como no PDF).
        let moldura = desenhar_para_dxf(projeto, plano.id, prancha, &plano.desenho, &opcoes.hoje);
        for (_, mensagem) in moldura.avisos {
            avisar(
                &mut avisos,
                Some(plano.id),
                format!("Prancha «{}»: {mensagem}", prancha.nome),
            );
        }
        let ctx_sem_fator = Contexto {
            fator_do_tipo: 1.0,
            ..ctx_papel
        };
        let da_moldura = fusao.incorporar(
            &moldura.documento,
            moldura.documento.modelo.clone(),
            &ctx_sem_fator,
        );
        entidades.extend(da_moldura);
        if !titulos.is_empty() {
            let doc = desenhar_titulos(&titulos, &plano.desenho);
            let dos_titulos = fusao.incorporar(&doc, doc.modelo.clone(), &ctx_sem_fator);
            entidades.extend(dos_titulos);
        }

        let ordem = i32::try_from(indice + 1).unwrap_or(i32::MAX);
        fusao.doc.folhas.push(modelo::Folha {
            nome: nome.clone(),
            ordem,
            entidades,
            grupos: folha::grupos_do_layout(&nome, ordem, prancha),
        });
        layouts.push(LayoutDoDxf {
            prancha: plano.id,
            nome,
        });
    }
    fusao.doc.folha_ativa = Some(0);
    for a in std::mem::take(&mut fusao.avisos) {
        avisar(&mut avisos, None, a);
    }
    Ok(DocumentoDasPranchas {
        documento: fusao.doc,
        layouts,
        avisos,
    })
}
