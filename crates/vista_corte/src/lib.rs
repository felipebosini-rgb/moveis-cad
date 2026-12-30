//! Vista 2D do corte 3D, com linhas ocultas (SketchCraft podado em `third_party/sketchcraft-core`; ver o
//! `VENDORED.md` de lá, seção do corte 3D).
//!
//! Entra a cena em milímetros (malhas com triângulos e arestas de contorno, como a `MalhaMundo` da vista 3D) e
//! o plano de corte. Sai uma vista do `cad2d` (entidades de linha) em mm, em três camadas:
//! - `CORTE-VISTA`: as linhas visíveis;
//! - `CORTE-OCULTA` (tracejada): os trechos tapados, só com `beyond`;
//! - `CORTE-CORTADO` (grossa): o contorno cortado (interseção do plano com os triângulos).
//!
//! As coordenadas: no corte deitado (planta, normal vertical), as do próprio projeto. No corte vertical por dois
//! pontos, como em `cad2d::vistas::gerar_corte`: `h` (horizontal) a partir do `a` (ou do `b`, no lado direito) e `z`
//! a partir do piso (`OpcoesCorte::piso_mm`). Em pé ou inclinado (`Plano::novo`, sem `origem_h`), a horizontal é
//! `normal × Z` e o x pode sair negativo, sem espelho (ver `Quadro` em `oculta.rs`).
//!
//! O que fica do lado retirado do plano não entra no desenho (como no corte da vista 3D). Sem GPU: este crate
//! não depende de `vista3d`. A conversão da `CenaVista` para `MalhaCorte` fica no editor.
//! O prazo é o de `sketchcraft::deadline`: se ele passa antes do fim, sai `ErroCorte::Cancelado`.
//!
//! # Tampa (R2 da revisão do PR 145, resolvido no PR 2 do corte)
//!
//! O interior cortado é pintado com uma hachura sólida (`CORTE-TAMPA`), uma por região. As regiões vêm do
//! `section` do SketchCraft (`tampa.rs`), que encadeia o corte de cada peça em laços. Os traços que caem dentro de uma
//! tampa são tirados do desenho (o que está atrás do corte não aparece por cima da tampa, na tela nem no DXF/PDF).
//! A ordem das entidades no desenho é ocultas, visíveis, tampa e cortado.

use std::collections::BTreeMap;
use std::fmt;

use std::panic::AssertUnwindSafe;
use std::time::Duration;

use geo::{BooleanOps, LineString, MultiLineString, MultiPolygon, Polygon};

use cad2d::vistas::{AvisoDaVista, CodigoDeAviso, Vista};
use modelo::{
    COR_POR_CAMADA, Camada, ContornoHachura, Documento2D, ESPESSURA_POR_CAMADA, Entidade2D,
    Forma2D, Hachura, Linha, Propriedades, TipoLinha, VerticePoli, Vetor3D,
};
use sketchcraft::deadline;

pub mod contorno;
mod emenda;
mod oculta;
mod plano;
mod tampa;

pub use plano::{Plano, V3};

/// Camada das linhas visíveis do corte.
pub const CAMADA_VISTA: &str = "CORTE-VISTA";
/// Camada dos trechos tapados (tracejada), só quando as ocultas estão ligadas.
pub const CAMADA_OCULTA: &str = "CORTE-OCULTA";
/// Camada do contorno cortado (grosso).
pub const CAMADA_CORTADO: &str = "CORTE-CORTADO";
/// Mensagem quando o cálculo da tampa para sem terminar (erro interno ou pânico no encadeamento).
const MSG_TAMPA: &str = "não foi possível calcular a tampa do corte";

/// Camada da tampa: a hachura sólida do interior cortado (por baixo do contorno grosso).
pub const CAMADA_TAMPA: &str = "CORTE-TAMPA";

/// Escala padrão do desenho (1:50).
pub const ESCALA_PADRAO: u32 = 50;
/// Maior denominador de escala aceito (1:1000). Fora de 1 a 1000 o desenho não sai (`EscalaInvalida`).
pub const ESCALA_MAXIMA: u32 = 1000;

const TRACEJADO: &str = "DASHED";

/// Teto de entidades da vista por padrão. Uma linha de desenho ocupa cerca de 650 bytes de JSON no `.axarq` e o
/// limite de uma entrada JSON é 64 MiB: passando de ~100 mil entidades o projeto deixa de gravar. Com 80 mil há
/// folga, e o editor ainda mede o JSON antes de guardar a vista (o total do arquivo).
pub const TETO_DE_ENTIDADES_PADRAO: usize = 80_000;

/// Uma malha da cena, em milímetros (Z para cima). Triângulos e arestas indexam `posicoes`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MalhaCorte {
    pub posicoes: Vec<V3>,
    pub triangulos: Vec<[u32; 3]>,
    /// Arestas de contorno e de quina (o que se desenha em linha).
    pub arestas: Vec<[u32; 2]>,
}

/// Opções do desenho da vista.
#[derive(Clone, Debug, PartialEq)]
pub struct OpcoesCorte {
    /// Denominador da escala (50 = 1:50), de 1 a `ESCALA_MAXIMA`.
    pub escala: u32,
    /// Desenha os trechos tapados, tracejados (camada `CORTE-OCULTA`).
    pub beyond: bool,
    /// Usa a cobertura do `hidden` para responder "tapado" mais depressa (o desenho é o mesmo). Para testes.
    pub cover: bool,
    /// Data e hora do desenho, para o nome da vista ("Corte 3D (data_hora)").
    pub data_hora: String,
    /// Teto de entidades da vista ([`TETO_DE_ENTIDADES_PADRAO`], 80 mil, por padrão: cabe no `.axarq`). Passando dele, o desenho sai parcial com
    /// um aviso `LimiteDeEntidades`; a ordem de corte é o cortado, depois a tampa, as visíveis e por último as ocultas.
    pub max_entidades: usize,
    /// Cota do piso (mm), de onde a vertical do corte vertical conta (como o piso do nível no `cad2d`). Só vale com
    /// `origem_h`, ou seja, no corte vertical por dois pontos; na planta e em pé ou inclinado não entra. Padrão 0.
    pub piso_mm: f64,
}

impl Default for OpcoesCorte {
    fn default() -> Self {
        OpcoesCorte {
            escala: ESCALA_PADRAO,
            beyond: false,
            cover: true,
            data_hora: String::new(),
            max_entidades: TETO_DE_ENTIDADES_PADRAO,
            piso_mm: 0.0,
        }
    }
}

/// A vista gerada, com o nome dela ("Corte 3D (data_hora)").
#[derive(Clone, Debug, PartialEq)]
pub struct VistaDeCorte {
    pub nome: String,
    pub vista: Vista,
}

/// Por que o desenho não saiu.
#[derive(Clone, Debug, PartialEq)]
pub enum ErroCorte {
    /// Uma posição não é finita, ou um índice aponta fora da lista de posições.
    NumeroInvalido(String),
    /// A escala não está entre 1 e `ESCALA_MAXIMA`.
    EscalaInvalida(String),
    /// O cálculo das linhas ocultas parou sem terminar (erro interno ou de um operário).
    Falha(String),
    /// O prazo da operação (`sketchcraft::deadline`) passou antes de o desenho terminar.
    Cancelado,
}

impl fmt::Display for ErroCorte {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroCorte::NumeroInvalido(m) | ErroCorte::EscalaInvalida(m) | ErroCorte::Falha(m) => {
                f.write_str(m)
            }
            ErroCorte::Cancelado => {
                f.write_str("a vista do corte foi cancelada porque passou do prazo")
            }
        }
    }
}

impl std::error::Error for ErroCorte {}

/// A malha de todas as peças, numa só (os índices das outras são deslocados).
pub(crate) struct Malha {
    pub posicoes: Vec<V3>,
    pub triangulos: Vec<[u32; 3]>,
    pub arestas: Vec<[u32; 2]>,
}

/// Gera a vista 2D do corte com um prazo: passado `prazo` (contado a partir daqui), sai `ErroCorte::Cancelado`. É o
/// prazo de segurança da janela (o cálculo de uma cena grande leva segundos, e uma thread não pode ficar sem fim).
pub fn gerar_vista_corte_com_prazo(
    malhas: &[MalhaCorte],
    plano: &Plano,
    opcoes: &OpcoesCorte,
    prazo: Duration,
) -> Result<VistaDeCorte, ErroCorte> {
    deadline::scope(prazo, || gerar_vista_corte(malhas, plano, opcoes))
}

/// Gera a vista 2D do corte. Sem nada do lado que fica (cena vazia, plano sem peças), sai uma vista sem linhas
/// e com o aviso `VistaVazia`.
pub fn gerar_vista_corte(
    malhas: &[MalhaCorte],
    plano: &Plano,
    opcoes: &OpcoesCorte,
) -> Result<VistaDeCorte, ErroCorte> {
    if !(1..=ESCALA_MAXIMA).contains(&opcoes.escala) {
        return Err(ErroCorte::EscalaInvalida(format!(
            "a escala 1:{} não existe: use de 1:1 a 1:{ESCALA_MAXIMA}",
            opcoes.escala
        )));
    }
    if !opcoes.piso_mm.is_finite() {
        return Err(ErroCorte::NumeroInvalido(
            "a cota do piso não é um número finito".to_owned(),
        ));
    }
    let escala = opcoes.escala;
    let nome = format!("Corte 3D ({})", opcoes.data_hora);
    let malha = unir(malhas)?;
    let mut documento = documento(f64::from(escala));
    let mut avisos = Vec::new();
    if malha.posicoes.iter().any(|p| plano.fica(*p)) {
        let quadro = oculta::Quadro::novo(plano, opcoes.piso_mm);
        // Linhas ocultas e visíveis, pelo `hidden` do SketchCraft.
        let trechos =
            oculta::desenhar(&malha, plano, &quadro, escala, opcoes.beyond, opcoes.cover)?;
        let visiveis = trechos
            .iter()
            .filter(|t| !t.oculta)
            .map(|t| [t.a, t.b])
            .collect::<Vec<_>>();
        let ocultas = trechos
            .iter()
            .filter(|t| t.oculta)
            .map(|t| [t.a, t.b])
            .collect::<Vec<_>>();
        let visiveis = emenda::emendar(&visiveis);
        let ocultas = emenda::emendar(&ocultas);
        // Contorno cortado, no mesmo quadro que as linhas do `hidden`.
        let triangulos: Vec<[V3; 3]> = malha
            .triangulos
            .iter()
            .map(|t| t.map(|k| malha.posicoes[k as usize]))
            .collect();
        let cortado: Vec<emenda::Traco> = contorno::segmentos_do_corte(&triangulos, plano)
            .into_iter()
            .map(|(a, b)| [quadro.saida(a), quadro.saida(b)])
            .collect();
        let cortado = emenda::emendar(&cortado);
        // Tampa: as regiões cortadas, no mesmo quadro (cada região é o contorno de fora e os furos, em mm de papel).
        // Prazo e pânico do `section` ficam de fora da API, como no `hidden`.
        let regioes = match std::panic::catch_unwind(AssertUnwindSafe(|| {
            tampa::regioes(&malha, plano)
        })) {
            Ok(Ok(regioes)) => regioes,
            Ok(Err(mensagem)) => return Err(ErroCorte::Falha(mensagem)),
            Err(payload) if deadline::is_exceeded(&*payload) => return Err(ErroCorte::Cancelado),
            Err(_) => return Err(ErroCorte::Falha(MSG_TAMPA.to_owned())),
        };
        if deadline::over() {
            return Err(ErroCorte::Cancelado);
        }
        let tampas: Vec<Vec<Vec<[f64; 2]>>> = regioes
            .iter()
            .map(|r| {
                std::iter::once(&r.contorno)
                    .chain(r.furos.iter())
                    .map(|anel| sem_colineares(anel.iter().map(|p| quadro.saida(*p)).collect()))
                    .collect()
            })
            .collect();
        let visiveis = tirar_o_que_esta_sob_as_tampas(&visiveis, &tampas);
        let ocultas = tirar_o_que_esta_sob_as_tampas(&ocultas, &tampas);

        // Teto de entidades: cortado, depois tampa, depois visíveis e ocultas. Quanto couber, a ordem de desenho é
        // ocultas, visíveis, tampa e cortado: a tampa fica por cima do que está atrás do corte, e o contorno por cima dela.
        let total = cortado.len() + tampas.len() + visiveis.len() + ocultas.len();
        let mut restam = opcoes.max_entidades;
        let k_cortado = cortado.len().min(restam);
        restam -= k_cortado;
        let k_tampa = tampas.len().min(restam);
        restam -= k_tampa;
        let k_visiveis = visiveis.len().min(restam);
        restam -= k_visiveis;
        let k_ocultas = ocultas.len().min(restam);
        for t in &ocultas[..k_ocultas] {
            linha(&mut documento, CAMADA_OCULTA, t[0], t[1]);
        }
        for t in &visiveis[..k_visiveis] {
            linha(&mut documento, CAMADA_VISTA, t[0], t[1]);
        }
        for regiao in &tampas[..k_tampa] {
            tampa(&mut documento, regiao);
        }
        for t in &cortado[..k_cortado] {
            linha(&mut documento, CAMADA_CORTADO, t[0], t[1]);
        }
        if total > opcoes.max_entidades {
            avisos.push(AvisoDaVista {
                codigo: CodigoDeAviso::LimiteDeEntidades,
                objeto: None,
                mensagem: format!(
                    "A vista chegou ao teto de {} entidades; o resto não foi desenhado.",
                    opcoes.max_entidades
                ),
            });
        }
    }
    if documento.modelo.is_empty() {
        avisos.push(AvisoDaVista {
            codigo: CodigoDeAviso::VistaVazia,
            objeto: None,
            mensagem: "A vista saiu sem linhas: não há nada do lado que fica do plano.".to_owned(),
        });
    }
    Ok(VistaDeCorte {
        nome,
        vista: Vista {
            documento,
            avisos,
            paredes: 0,
            aberturas: 0,
            moveis: 0,
            cotas: 0,
            origens: BTreeMap::new(),
        },
    })
}

/// Junta as malhas numa, depois de conferir os números e os índices.
fn unir(malhas: &[MalhaCorte]) -> Result<Malha, ErroCorte> {
    let mut saida = Malha {
        posicoes: Vec::new(),
        triangulos: Vec::new(),
        arestas: Vec::new(),
    };
    for (i, m) in malhas.iter().enumerate() {
        if m.posicoes.iter().any(|p| !p.iter().all(|v| v.is_finite())) {
            return Err(ErroCorte::NumeroInvalido(format!(
                "a malha {} tem uma posição com número que não é finito",
                i + 1
            )));
        }
        let n = m.posicoes.len();
        let fora = m
            .triangulos
            .iter()
            .flatten()
            .chain(m.arestas.iter().flatten())
            .any(|&k| k as usize >= n);
        if fora {
            return Err(ErroCorte::NumeroInvalido(format!(
                "a malha {} tem um índice fora da lista de posições",
                i + 1
            )));
        }
        let base = saida.posicoes.len() as u32;
        saida.posicoes.extend_from_slice(&m.posicoes);
        saida
            .triangulos
            .extend(m.triangulos.iter().map(|t| t.map(|k| k + base)));
        saida
            .arestas
            .extend(m.arestas.iter().map(|e| e.map(|k| k + base)));
    }
    Ok(saida)
}

/// O documento com as três camadas da vista (tipos de linha em mm de papel, como as outras vistas).
fn documento(escala: f64) -> Documento2D {
    let mut doc = Documento2D::novo();
    doc.unidade = 4;
    doc.escala_tipos_linha = escala;
    let mut tracejado = TipoLinha::novo(TRACEJADO);
    tracejado.descricao = "Dashed".into();
    tracejado.elementos = vec![3.0, -1.5];
    doc.tipos_linha.push(tracejado);
    // Nome, cor ACI, tipo de linha e espessura (centésimos de mm).
    const CAMADAS: [(&str, i32, &str, i32); 4] = [
        (CAMADA_VISTA, 7, "Continuous", 25),
        (CAMADA_OCULTA, 8, TRACEJADO, 13),
        (CAMADA_CORTADO, 7, "Continuous", 50),
        (CAMADA_TAMPA, 8, "Continuous", 13),
    ];
    for (nome, cor, tipo, espessura) in CAMADAS {
        let mut c = Camada::nova(nome);
        c.cor = cor;
        c.tipo_linha = tipo.into();
        c.espessura = espessura;
        doc.camadas.push(c);
    }
    doc
}

/// Tira dos traços o que cai dentro das tampas. A tela desenha todo o preenchimento antes de todos os traços, então
/// sem isso as linhas de trás do corte apareceriam por cima da tampa. Os traços na borda ficam (o contorno cortado
/// os cobre por cima).
fn tirar_o_que_esta_sob_as_tampas(
    tracos: &[emenda::Traco],
    tampas: &[Vec<Vec<[f64; 2]>>],
) -> Vec<emenda::Traco> {
    if tampas.is_empty() || tracos.is_empty() {
        return tracos.to_vec();
    }
    let anel =
        |a: &[[f64; 2]]| LineString::from(a.iter().map(|p| (p[0], p[1])).collect::<Vec<_>>());
    let mut restantes = MultiLineString::new(
        tracos
            .iter()
            .map(|t| LineString::from(vec![(t[0][0], t[0][1]), (t[1][0], t[1][1])]))
            .collect(),
    );
    for regiao in tampas {
        let Some((contorno, furos)) = regiao.split_first() else {
            continue;
        };
        let area = MultiPolygon::new(vec![Polygon::new(
            anel(contorno),
            furos.iter().map(|h| anel(h)).collect(),
        )]);
        // `clip` com `invert`: o que sobra de cada traço fora da região.
        restantes = area.clip(&restantes, true);
    }
    restantes
        .0
        .iter()
        .flat_map(|l| l.0.windows(2).map(|w| [[w[0].x, w[0].y], [w[1].x, w[1].y]]))
        .filter(|t| t[0] != t[1])
        .collect()
}

/// Tira os pontos que estão no meio de um trecho reto (colineares com os vizinhos). A diagonal de uma face lateral
/// parte o segmento do corte e deixaria vértice a mais na hachura (e mais peso no arquivo).
fn sem_colineares(anel: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let n = anel.len();
    if n < 4 {
        return anel;
    }
    let mut saida: Vec<[f64; 2]> = Vec::with_capacity(n);
    for i in 0..n {
        let (ant, cur, prox) = (anel[(i + n - 1) % n], anel[i], anel[(i + 1) % n]);
        let (ux, uy) = (cur[0] - ant[0], cur[1] - ant[1]);
        let (vx, vy) = (prox[0] - cur[0], prox[1] - cur[1]);
        let cruz = ux * vy - uy * vx;
        let escala = (ux.hypot(uy) * vx.hypot(vy)).max(f64::MIN_POSITIVE);
        // Reto (seno quase zero) e no mesmo sentido: o ponto do meio não muda o contorno.
        let reto = cruz.abs() <= 1e-9 * escala && ux * vx + uy * vy > 0.0;
        if !reto {
            saida.push(cur);
        }
    }
    if saida.len() < 3 { anel } else { saida }
}

/// Acrescenta uma região cortada (mm do projeto): o primeiro anel é o contorno de fora, os outros são furos. É uma
/// hachura sólida (`SOLID`) com o estilo 1 (externo), então os furos saem vazados pela regra par-ímpar.
fn tampa(doc: &mut Documento2D, regiao: &[Vec<[f64; 2]>]) {
    if regiao
        .iter()
        .any(|anel| anel.len() < 3 || anel.iter().flatten().any(|v| !v.is_finite()))
    {
        return;
    }
    let mut h = Hachura::default();
    h.definir_solida();
    for (i, anel) in regiao.iter().enumerate() {
        h.contornos.push(ContornoHachura {
            flags: if i == 0 { 3 } else { 2 },
            vertices: anel
                .iter()
                .map(|p| VerticePoli::novo(p[0], p[1], 0.0))
                .collect(),
            fechado: true,
            bordas: Vec::new(),
        });
    }
    let comuns = Propriedades {
        camada: CAMADA_TAMPA.to_owned(),
        cor: COR_POR_CAMADA,
        espessura: ESPESSURA_POR_CAMADA,
        ..Propriedades::default()
    };
    doc.modelo
        .push(Entidade2D::com_propriedades(Forma2D::Hachura(h), comuns));
}

/// Acrescenta uma linha (mm do projeto) à camada dada.
fn linha(doc: &mut Documento2D, camada: &str, a: [f64; 2], b: [f64; 2]) {
    if !a.iter().chain(b.iter()).all(|v| v.is_finite()) {
        return;
    }
    let forma = Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(a[0], a[1], 0.0),
        fim: Vetor3D::novo(b[0], b[1], 0.0),
    });
    let comuns = Propriedades {
        camada: camada.to_owned(),
        cor: COR_POR_CAMADA,
        espessura: ESPESSURA_POR_CAMADA,
        ..Propriedades::default()
    };
    doc.modelo.push(Entidade2D::com_propriedades(forma, comuns));
}
