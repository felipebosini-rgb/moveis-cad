//! A prancha na tela e no papel (etapa 6A do CAD 2D, parte 2): a folha do projeto montada com
//! as vistas **geradas do modelo atual**, na escala de cada vista, o desenho livre de cada
//! vista por cima, a moldura da área útil e o carimbo com os campos automáticos.
//!
//! [`montar_prancha`] lê o [`Projeto`] e devolve uma [`Exibicao`] (as mesmas primitivas que a
//! aba Planta e o futuro PDF desenham), sem gravar nada: as linhas geradas, a moldura e o
//! carimbo existem só na exibição. A prancha muda sozinha quando o modelo muda.
//!
//! # Como cada janela é montada
//!
//! A folha é a aberta do desenho de dono `Prancha` ([`DonoDesenho::Prancha`](modelo::DonoDesenho)).
//! A montagem reaproveita o percurso de [`Exibicao::montar_folha`] (recorte pelo retângulo ou
//! pelo contorno, giro, camadas congeladas só na janela, janela desligada, janela 1 que é a
//! própria folha) e só troca **o que a janela mostra**:
//!
//! | A janela | Mostra |
//! |---|---|
//! | sem vista (`vista` vazia) | o modelo do próprio desenho da prancha, na escala gravada na janela (comportamento de antes da 6A) |
//! | com vista que existe | a vista gerada do modelo atual e, por cima, o desenho livre da vista, **na escala da vista** |
//! | com vista apagada, ou cujo alvo (parede, móvel, ambiente, nível) sumiu | só a borda, e um [`AvisoDaPrancha`] |
//! | desligada | só a borda |
//! | fora da área visível ([`OpcoesDaPrancha::area_visivel`]) | só a borda; a vista **não é gerada** |
//!
//! # O título de cada janela
//!
//! Embaixo de cada janela de vista desenhada a montagem escreve o **nome da vista** e
//! "ESC. 1:n" (ver o módulo `titulos`), na faixa de 12 mm que a janela nova reserva. Vale para
//! todo tipo de vista, e o título genérico que o gerador das vistas verticais escrevia dentro do
//! desenho ("ELEVAÇÃO") fica desligado na prancha ([`ParametrosVista::titulo`]
//! (crate::vistas::ParametrosVista)); fora da prancha o gerador continua escrevendo.
//! [`OpcoesDaPrancha::titulos_das_janelas`] desliga. A **borda** das janelas só aparece na tela
//! ([`OpcoesDaPrancha::bordas_das_janelas`]): o PDF e a impressão a tiram.
//!
//! # A escala da janela de vista
//!
//! **A escala é da vista, não da janela.** O papel/modelo de uma janela de vista é
//! `1 / denominador` (mm de papel por mm do modelo; o desenho da prancha é lido em mm). A
//! `altura_vista` gravada na janela (grupo 45 do VIEWPORT, o que o AutoCAD usaria para a escala)
//! é **ignorada**: a vista manda, porque o texto, as setas e as cotas dela já estão na escala
//! da vista. Uma janela que veio de um DXF com outra escala gravada continua válida: mostra a
//! vista na escala da vista e a montagem avisa
//! ([`CodigoDoAvisoDaPrancha::EscalaDaJanelaDiferente`]). O centro da janela (`centro_vista`), o
//! `alvo` e o `giro` valem como sempre: `centro_vista` é o ponto da vista, em mm do modelo, que
//! fica no meio da janela.
//!
//! # Cache e versão
//!
//! Cada vista é gerada uma vez por versão do modelo e guardada no [`CacheDeVistas`]; ver a
//! chave lá. A mesma vista em várias janelas, e uma prancha remontada sem mudança no modelo, não
//! geram nada de novo; o cache guarda **só as primitivas** da vista (em mm do modelo, a
//! tolerância das curvas já na escala dela), e a janela só as posiciona no papel (escala, giro,
//! deslocamento, recorte, camadas congeladas). O documento gerado e o desenho livre não ficam no
//! cache ([`gerar_documentos_da_vista`] os dá sob demanda). O cache tem teto de vistas e de
//! bytes estimados ([`MAX_VISTAS_NO_CACHE`], [`MAX_BYTES_DO_CACHE`]) e a chave inclui a
//! identidade do projeto ([`IdentidadeDoProjeto`]). O custo medido está no rastreio.
//!
//! # O desenho livre da vista
//!
//! É lido como o gerado: em mm do modelo, com os tipos de linha em mm de papel
//! (`$LTSCALE` = denominador) e o estilo de cota `AX-COTA` na escala da vista
//! ([`preparar_desenho_da_vista`](crate::vistas::preparar_desenho_da_vista)); as cotas dele
//! ligadas a objetos do projeto são religadas ([`religar_cotas`](crate::vistas::religar_cotas))
//! ao modelo atual **na exibição** (o que está gravado no projeto não muda; quem edita a vista
//! grava a religação num passo de desfazer).

mod cache;
pub(crate) mod carimbo;
mod importar;
mod incorporar;
pub(crate) mod titulos;
mod vista;

use std::collections::HashMap;
use std::sync::Arc;

use modelo::{
    DefinicaoDeVista, Documento2D, Entidade2D, Folha, Forma2D, Id, Janela, Prancha, Projeto,
};

pub use cache::{
    CacheDeVistas, IdentidadeDoProjeto, MAX_BYTES_DO_CACHE, MAX_VISTAS_NO_CACHE, VersaoDoModelo,
};
pub use carimbo::{
    AREA_MINIMA_DO_CARIMBO, LARGURA_DO_CARIMBO, NOME_DO_BLOCO_PADRAO, altura_do_carimbo,
    bloco_do_carimbo_padrao,
};
pub use importar::{
    APELIDOS_DAS_ETIQUETAS, CampoImportado, CandidatoDeCarimbo, CarimboImportado, DestinoDoCampo,
    ErroDoCarimbo, MAX_ATRIBUTOS_DO_CARIMBO, MAX_BYTES_DO_DXF_DO_CARIMBO, MAX_CANDIDATOS,
    MAX_ENTIDADES_DO_CARIMBO, MAX_ENTIDADES_DO_DXF_DO_CARIMBO, MAX_ENTIDADES_EXPANDIDAS,
    MAX_MEDIDA_DO_CARIMBO_MM, MAX_PROFUNDIDADE_DE_BLOCOS, OpcoesDaImportacao, OrigemDoCandidato,
    PacoteDoCarimbo, casar_etiqueta, chave_da_etiqueta, importar_carimbo_dxf, limpar_nome_de_bloco,
};
pub use incorporar::{Incorporacao, incorporar_carimbo};
pub(crate) use vista::parametros_da_prancha;
pub use vista::{
    DocumentosDaVista, EstadoDaVista, VistaDaPrancha, avisos_da_vista_com_etiquetas,
    estado_e_documentos_da_vista, etiquetas_da_vista, gerar_documentos_da_vista,
    gerar_documentos_da_vista_com_etiquetas, gerar_vista, gerar_vista_para_saida,
    olhar_da_elevacao,
};

use crate::exibicao::{ConteudoDaVista, Exibicao, OpcoesExibicao, VistasDasJanelas};
use crate::vistas::LimitesDaVista;

/// Quantos avisos de uma mesma vista entram nos avisos da prancha (o resto vira uma linha de
/// resumo): uma vista com milhares de cotas soltas não pode encher a lista.
pub const MAX_AVISOS_POR_VISTA: usize = 20;

/// "e mais 1 aviso." ou "e mais N avisos.": o aviso que conta o que ficou de fora de uma lista.
pub(crate) fn e_mais_avisos(n: usize) -> String {
    if n == 1 {
        "e mais 1 aviso.".to_owned()
    } else {
        format!("e mais {n} avisos.")
    }
}

/// Diferença relativa (1 parte em mil) a partir da qual a escala gravada na janela é dita
/// diferente da da vista.
const TOLERANCIA_DA_ESCALA: f64 = 1e-3;

/// As opções da montagem da prancha.
#[derive(Clone, Debug)]
pub struct OpcoesDaPrancha {
    /// As opções da exibição (tolerância das curvas, tetos).
    pub exibicao: OpcoesExibicao,
    /// Os tetos de geração de cada vista.
    pub limites_das_vistas: LimitesDaVista,
    /// A data de hoje (`AAAA-MM-DD`) para o campo "data" do carimbo quando ele não tem data de
    /// emissão: o `modelo` não tem relógio, quem chama informa. Vazia: o campo fica vazio.
    pub hoje: String,
    /// A área visível do papel, `[x mínimo, y mínimo, x máximo, y máximo]` em mm. Janela de vista
    /// que não cruza a área **não é gerada** (só a borda aparece). `None`: tudo é visível.
    pub area_visivel: Option<[f64; 4]>,
    /// Desenha o contorno do papel, a moldura da área útil e o carimbo.
    pub moldura_e_carimbo: bool,
    /// Escreve embaixo de cada janela de vista desenhada o nome da vista e a escala
    /// ("ESC. 1:50"), na camada `AX-TITULO-VISTA`.
    pub titulos_das_janelas: bool,
    /// Desenha a borda das janelas. `true` na tela (é por onde se pega e se vê a janela);
    /// `false` no PDF e na impressão: a borda é só enquadramento, como a viewport numa camada que
    /// não imprime (`Defpoints`) do AutoCAD.
    pub bordas_das_janelas: bool,
}

impl Default for OpcoesDaPrancha {
    fn default() -> Self {
        OpcoesDaPrancha {
            exibicao: OpcoesExibicao::default(),
            limites_das_vistas: LimitesDaVista::default(),
            hoje: String::new(),
            area_visivel: None,
            moldura_e_carimbo: true,
            titulos_das_janelas: true,
            bordas_das_janelas: true,
        }
    }
}

/// O tipo de problema que um aviso da prancha conta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CodigoDoAvisoDaPrancha {
    /// A prancha não tem desenho (folha): foi montada como uma folha vazia.
    SemDesenho,
    /// A janela aponta para uma vista que não existe (apagada): só a borda.
    VistaInexistente,
    /// A vista existe mas o alvo dela sumiu, ou ela não pode ser gerada: só a borda.
    VistaIndisponivel,
    /// Aviso da geração da vista (objeto de fora, cota solta, teto...).
    DaVista,
    /// A escala gravada na janela não é a da vista: vale a da vista.
    EscalaDaJanelaDiferente,
    /// O desenho da prancha não está em mm: a moldura e o carimbo não foram desenhados.
    UnidadeDoPapel,
    /// O carimbo não cabe na área útil: o padrão não foi desenhado, ou o bloco da empresa é maior
    /// que ela e foi desenhado saindo das margens.
    CarimboNaoCabe,
    /// O bloco do carimbo não existe, está vazio ou não tem atributos.
    CarimboSemBloco,
    /// A janela não cabe inteira na folha (por exemplo depois de trocar o formato com a janela
    /// travada): o que passa da borda do papel não sai na impressão.
    JanelaForaDaFolha,
    /// Aviso da exibição (curva simplificada, teto de primitivas...).
    DaExibicao,
}

/// Um aviso da montagem da prancha.
#[derive(Clone, Debug, PartialEq)]
pub struct AvisoDaPrancha {
    pub codigo: CodigoDoAvisoDaPrancha,
    /// A janela a que o aviso se refere, se houver.
    pub janela: Option<Id<Entidade2D>>,
    /// A vista a que o aviso se refere, se houver.
    pub vista: Option<Id<DefinicaoDeVista>>,
    /// A mensagem, em português.
    pub mensagem: String,
}

/// O que a montagem fez com uma janela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SituacaoDaJanela {
    /// Sem vista: mostra o modelo do próprio desenho da prancha.
    DoModelo,
    /// Janela de vista desenhada.
    Desenhada,
    /// Fora da área visível: só a borda, a vista não foi gerada (nem tirada do cache).
    ForaDaArea,
    /// Vista apagada ou com o alvo sumido: só a borda, com aviso.
    Indisponivel,
    /// Janela desligada (ou a janela 1, a da própria folha): só a borda.
    Desligada,
}

/// O resumo de uma janela da prancha montada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JanelaMontada {
    pub janela: Id<Entidade2D>,
    pub numero: i32,
    pub vista: Option<Id<DefinicaoDeVista>>,
    pub situacao: SituacaoDaJanela,
}

/// A prancha montada.
#[derive(Clone, Debug)]
pub struct ExibicaoDaPrancha {
    /// Tudo o que se desenha: as entidades da folha, as vistas nas janelas, a moldura e o carimbo.
    pub exibicao: Exibicao,
    /// Largura e altura do papel, em mm.
    pub papel: (f64, f64),
    pub avisos: Vec<AvisoDaPrancha>,
    pub janelas: Vec<JanelaMontada>,
    /// Quantas vistas esta chamada gerou (cache frio ou modelo mudado).
    pub vistas_geradas: usize,
    /// Quantas vistas esta chamada tirou do cache.
    pub vistas_do_cache: usize,
}

/// Por que a prancha não pôde ser montada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErroDaPrancha {
    /// A prancha não existe no projeto.
    PranchaInexistente,
}

impl std::fmt::Display for ErroDaPrancha {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroDaPrancha::PranchaInexistente => f.write_str("A prancha não existe no projeto."),
        }
    }
}

impl std::error::Error for ErroDaPrancha {}

fn janelas_da_folha(folha: &Folha) -> impl Iterator<Item = (Id<Entidade2D>, &Janela)> {
    folha.entidades.iter().filter_map(|e| match &e.forma {
        Forma2D::Janela(j) => Some((e.id, j)),
        _ => None,
    })
}

/// O retângulo da janela cruza a área visível? A janela está na unidade do desenho da prancha
/// (`mm_por_unidade` mm por unidade) e a área é em **mm** (O4 da revisão do 6A: um desenho em
/// polegadas comparava polegadas com mm). `false` se o retângulo não é finito.
fn cruza(j: &Janela, area: [f64; 4], mm_por_unidade: f64) -> bool {
    let (hl, ha) = (j.largura / 2.0, j.altura / 2.0);
    let (x0, y0, x1, y1) = (
        (j.centro.x - hl) * mm_por_unidade,
        (j.centro.y - ha) * mm_por_unidade,
        (j.centro.x + hl) * mm_por_unidade,
        (j.centro.y + ha) * mm_por_unidade,
    );
    if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
        return false;
    }
    x1 >= area[0] && x0 <= area[2] && y1 >= area[1] && y0 <= area[3]
}

/// A janela cabe inteira no papel `[0, largura] x [0, altura]` (mm)? Números que não são finitos
/// contam como fora.
fn janela_cabe_no_papel(j: &Janela, mm_por_unidade: f64, largura: f64, altura: f64) -> bool {
    let (hl, ha) = (j.largura / 2.0, j.altura / 2.0);
    let (x0, y0, x1, y1) = (
        (j.centro.x - hl) * mm_por_unidade,
        (j.centro.y - ha) * mm_por_unidade,
        (j.centro.x + hl) * mm_por_unidade,
        (j.centro.y + ha) * mm_por_unidade,
    );
    let tol = 1e-6;
    x0 >= -tol && y0 >= -tol && x1 <= largura + tol && y1 <= altura + tol
}

/// Monta a prancha `prancha_id` do projeto para a `versao` dele (a identidade da instância do
/// projeto e o número que sobe a cada mudança dele; ver [`CacheDeVistas`]).
///
/// # Erros
///
/// Só [`ErroDaPrancha::PranchaInexistente`]. Todo o resto (vista apagada, alvo sumido, janela com
/// números ruins, desenho da prancha ausente) vira aviso e a prancha sai montada.
pub fn montar_prancha(
    projeto: &Projeto,
    prancha_id: Id<Prancha>,
    versao: VersaoDoModelo,
    cache: &mut CacheDeVistas,
    opcoes: &OpcoesDaPrancha,
) -> Result<ExibicaoDaPrancha, ErroDaPrancha> {
    let prancha = projeto
        .obter(prancha_id)
        .ok_or(ErroDaPrancha::PranchaInexistente)?;
    let mut avisos: Vec<AvisoDaPrancha> = Vec::new();

    // O desenho da prancha e a folha aberta.
    let inicial;
    let desenho: &Documento2D = match projeto.vista().desenho_da_prancha(prancha_id) {
        Some((_, d)) => &d.documento,
        None => {
            avisos.push(AvisoDaPrancha {
                codigo: CodigoDoAvisoDaPrancha::SemDesenho,
                janela: None,
                vista: None,
                mensagem: "A prancha ainda não tem desenho: foi montada vazia.".to_owned(),
            });
            inicial = prancha.documento_inicial();
            &inicial
        }
    };
    let vazia;
    let folha: &Folha = match desenho
        .folha_ativa
        .and_then(|i| desenho.folhas.get(i))
        .or_else(|| desenho.folhas.first())
    {
        Some(f) => f,
        None => {
            vazia = Folha::nova(prancha.nome.clone());
            &vazia
        }
    };

    // Que vistas as janelas pedem: as visíveis, sem repetir.
    let mm_do_papel = crate::exibicao::mm_por_unidade(desenho.unidade);
    let mut pedidas: Vec<Id<DefinicaoDeVista>> = Vec::new();
    for (_, j) in janelas_da_folha(folha) {
        let Some(v) = j.vista else { continue };
        if j.numero == 1 || j.estado == 0 || pedidas.contains(&v) {
            continue;
        }
        if opcoes.area_visivel.is_none_or(|a| cruza(j, a, mm_do_papel)) {
            pedidas.push(v);
        }
    }
    let (geradas_antes, acertos_antes) = (cache.geradas(), cache.acertos());
    cache.comecar_montagem(pedidas.len());
    let prontas: Vec<(Id<DefinicaoDeVista>, Arc<VistaDaPrancha>)> = pedidas
        .iter()
        .map(|&v| {
            (
                v,
                cache.obter(
                    projeto,
                    v,
                    versao,
                    opcoes.limites_das_vistas,
                    &opcoes.exibicao,
                ),
            )
        })
        .collect();
    cache.encerrar_montagem();
    let vistas_geradas = usize::try_from(cache.geradas() - geradas_antes).unwrap_or(usize::MAX);
    let vistas_do_cache = usize::try_from(cache.acertos() - acertos_antes).unwrap_or(usize::MAX);

    // O mapa do que cada vista mostra.
    let mut mapa: VistasDasJanelas<'_> = HashMap::new();
    for (id, v) in &prontas {
        let conteudo = match (&v.estado, &v.definicao) {
            (EstadoDaVista::Pronta, Some(d)) => ConteudoDaVista::Pronto {
                exibicoes: vec![&v.exibicao],
                denominador: d.escala.denominador(),
            },
            (EstadoDaVista::Indisponivel(m), _) => ConteudoDaVista::Indisponivel(m.clone()),
            (EstadoDaVista::Pronta, None) => {
                ConteudoDaVista::Indisponivel("A vista não existe.".to_owned())
            }
        };
        mapa.insert(*id, conteudo);
    }
    let mut janelas: Vec<JanelaMontada> = Vec::new();
    let mut titulos: Vec<titulos::TituloDeJanela> = Vec::new();
    let mut avisadas: Vec<Id<DefinicaoDeVista>> = Vec::new();
    let (papel_l, papel_a) = prancha.formato.dimensoes();
    for (id_j, j) in janelas_da_folha(folha) {
        if j.numero != 1 && !janela_cabe_no_papel(j, mm_do_papel, papel_l, papel_a) {
            avisos.push(AvisoDaPrancha {
                codigo: CodigoDoAvisoDaPrancha::JanelaForaDaFolha,
                janela: Some(id_j),
                vista: j.vista,
                mensagem: format!(
                    "Janela {}: passa da borda da folha ({papel_l:.0} x {papel_a:.0} mm); o que \
                     sai do papel não é impresso.",
                    j.numero
                ),
            });
        }
        let situacao = match j.vista {
            _ if j.numero == 1 || j.estado == 0 => SituacaoDaJanela::Desligada,
            None => SituacaoDaJanela::DoModelo,
            Some(v) => match mapa.get(&v) {
                None => {
                    mapa.insert(v, ConteudoDaVista::Adiada);
                    SituacaoDaJanela::ForaDaArea
                }
                Some(ConteudoDaVista::Adiada) => SituacaoDaJanela::ForaDaArea,
                Some(ConteudoDaVista::Indisponivel(m)) => {
                    let codigo = if projeto.obter(v).is_none() {
                        CodigoDoAvisoDaPrancha::VistaInexistente
                    } else {
                        CodigoDoAvisoDaPrancha::VistaIndisponivel
                    };
                    avisos.push(AvisoDaPrancha {
                        codigo,
                        janela: Some(id_j),
                        vista: Some(v),
                        mensagem: format!("Janela {}: {m}", j.numero),
                    });
                    SituacaoDaJanela::Indisponivel
                }
                Some(ConteudoDaVista::Pronto { denominador, .. }) => {
                    let esperada = 1.0 / f64::from(*denominador);
                    if j.altura_vista > 0.0 && j.altura > 0.0 {
                        let gravada = j.altura / j.altura_vista;
                        if (gravada - esperada).abs() > esperada * TOLERANCIA_DA_ESCALA {
                            avisos.push(AvisoDaPrancha {
                                codigo: CodigoDoAvisoDaPrancha::EscalaDaJanelaDiferente,
                                janela: Some(id_j),
                                vista: Some(v),
                                mensagem: format!(
                                    "Janela {}: a escala gravada nela (1:{}) não é a da vista \
                                     (1:{denominador}); vale a da vista.",
                                    j.numero,
                                    arredondar(1.0 / gravada)
                                ),
                            });
                        }
                    }
                    let nome = projeto.obter(v).map(|d| {
                        if d.nome.trim().is_empty() {
                            d.tipo.rotulo().to_owned()
                        } else {
                            d.nome.clone()
                        }
                    });
                    let quadro = projeto
                        .obter(v)
                        .is_some_and(|d| d.tipo.e_quadro_de_marcenaria());
                    if !quadro {
                        titulos.push(titulos::TituloDeJanela {
                            centro_x: j.centro.x * mm_do_papel,
                            y_baixo: (j.centro.y - j.altura / 2.0) * mm_do_papel,
                            largura: j.largura * mm_do_papel,
                            altura: j.altura * mm_do_papel,
                            nome: nome.unwrap_or_default(),
                            escala: format!("ESC. 1:{denominador}"),
                        });
                    }
                    SituacaoDaJanela::Desenhada
                }
            },
        };
        janelas.push(JanelaMontada {
            janela: id_j,
            numero: j.numero,
            vista: j.vista,
            situacao,
        });
    }
    // Os avisos de cada vista desenhada, uma vez cada.
    for (id, v) in &prontas {
        if avisadas.contains(id) || !matches!(v.estado, EstadoDaVista::Pronta) {
            continue;
        }
        avisadas.push(*id);
        let nome = v.definicao.as_ref().map_or("", |d| d.nome.as_str());
        for a in v.avisos.iter().take(MAX_AVISOS_POR_VISTA) {
            avisos.push(AvisoDaPrancha {
                codigo: CodigoDoAvisoDaPrancha::DaVista,
                janela: None,
                vista: Some(*id),
                mensagem: format!("Vista «{nome}»: {}", a.mensagem),
            });
        }
        if v.avisos.len() > MAX_AVISOS_POR_VISTA {
            avisos.push(AvisoDaPrancha {
                codigo: CodigoDoAvisoDaPrancha::DaVista,
                janela: None,
                vista: Some(*id),
                mensagem: format!(
                    "Vista «{nome}»: {}",
                    e_mais_avisos(v.avisos.len() - MAX_AVISOS_POR_VISTA)
                ),
            });
        }
    }

    let mut exibicao = Exibicao::montar_folha_com_vistas(desenho, folha, &mapa, &opcoes.exibicao);

    // A borda das janelas só aparece na tela: no papel ela é enquadramento (as primitivas dela
    // vêm da entidade janela, ou do contorno que a recorta).
    if !opcoes.bordas_das_janelas {
        let mut bordas: std::collections::HashSet<Id<Entidade2D>> =
            std::collections::HashSet::new();
        for (id_j, j) in janelas_da_folha(folha) {
            bordas.insert(id_j);
            bordas.extend(j.contorno);
        }
        exibicao
            .primitivas
            .retain(|p| p.origem.is_none_or(|o| !bordas.contains(&o)));
    }

    // O nome e a escala de cada vista, embaixo da janela.
    if opcoes.titulos_das_janelas && !titulos.is_empty() {
        let doc = titulos::desenhar(&titulos, desenho);
        let x = Exibicao::montar(&doc, &opcoes.exibicao);
        exibicao.primitivas.extend(x.primitivas);
        for a in x.avisos {
            exibicao.avisar(a);
        }
    }

    // A moldura e o carimbo, por cima.
    if opcoes.moldura_e_carimbo {
        if desenho.unidade == 4 || desenho.unidade == 0 {
            let moldura = carimbo::desenhar(projeto, prancha_id, prancha, desenho, &opcoes.hoje);
            let x = Exibicao::montar(&moldura.documento, &opcoes.exibicao);
            exibicao.primitivas.extend(x.primitivas);
            for a in x.avisos {
                exibicao.avisar(a);
            }
            for (codigo, mensagem) in moldura.avisos {
                avisos.push(AvisoDaPrancha {
                    codigo,
                    janela: None,
                    vista: None,
                    mensagem,
                });
            }
        } else {
            avisos.push(AvisoDaPrancha {
                codigo: CodigoDoAvisoDaPrancha::UnidadeDoPapel,
                janela: None,
                vista: None,
                mensagem: "O desenho da prancha não está em milímetros: a moldura e o carimbo \
                           não foram desenhados."
                    .to_owned(),
            });
        }
    }
    for texto in &exibicao.avisos {
        avisos.push(AvisoDaPrancha {
            codigo: CodigoDoAvisoDaPrancha::DaExibicao,
            janela: None,
            vista: None,
            mensagem: texto.clone(),
        });
    }
    Ok(ExibicaoDaPrancha {
        exibicao,
        papel: prancha.formato.dimensoes(),
        avisos,
        janelas,
        vistas_geradas,
        vistas_do_cache,
    })
}

fn arredondar(x: f64) -> String {
    if x.is_finite() {
        format!("{}", x.round())
    } else {
        "?".to_owned()
    }
}
