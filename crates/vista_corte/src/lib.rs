//! Vista 2D do corte 3D, com linhas ocultas (SketchCraft podado em `third_party/sketchcraft-core`; ver o
//! `VENDORED.md` de lá, seção do corte 3D).
//!
//! Entra a cena em milímetros (malhas com triângulos e arestas de contorno, como a `MalhaMundo` da vista 3D) e
//! o plano de corte. Sai uma vista do `cad2d` (entidades de linha) em mm, em três camadas:
//! - `CORTE-VISTA`: as linhas visíveis;
//! - `CORTE-OCULTA` (tracejada): os trechos tapados, só com `beyond`;
//! - `CORTE-CORTADO` (grossa): o contorno cortado (interseção do plano com os triângulos).
//!
//! As coordenadas: no corte horizontal (planta), as do próprio projeto. No corte vertical por dois pontos, como
//! em `cad2d::vistas::gerar_corte`: `h` (horizontal) a partir do `a` (ou do `b`, no lado direito) e `z` a partir
//! do piso (`OpcoesCorte::piso_mm`).
//!
//! O que fica do lado retirado do plano não entra no desenho (como no corte da vista 3D). Sem GPU: este crate
//! não depende de `vista3d`. A conversão da `CenaVista` para `MalhaCorte` fica no editor.
//! O prazo é o de `sketchcraft::deadline`: se ele passa antes do fim, sai `ErroCorte::Cancelado`.
//!
//! # Limitação conhecida (R2 da revisão do PR 145)
//!
//! O interior de um sólido cortado **não é tampado**. O `hidden` desenha o que está atrás do plano, e o
//! contorno cortado sai em segmentos por triângulo, sem encadear em laços. Assim, dentro de um corpo cortado
//! (um tronco de pirâmide ao meio, por exemplo) aparecem as arestas do interior (em chapas, só linhas duplicadas
//! sobre o contorno). A solução prevista é encadear o contorno em laços fechados e pôr uma hachura sólida neles
//! (`Forma2D::Hachura`), por cima das linhas. Não entrou neste PR: passa do limite de um ajuste pequeno, e falta
//! confirmar no montador do `cad2d` que o preenchimento tapa as linhas de trás.

use std::collections::BTreeMap;
use std::fmt;

use std::time::Duration;

use cad2d::vistas::{AvisoDaVista, CodigoDeAviso, Vista};
use modelo::{
    COR_POR_CAMADA, Camada, Documento2D, ESPESSURA_POR_CAMADA, Entidade2D, Forma2D, Linha,
    Propriedades, TipoLinha, Vetor3D,
};
use sketchcraft::deadline;

pub mod contorno;
mod emenda;
mod oculta;
mod plano;

pub use plano::{Plano, V3};

/// Camada das linhas visíveis do corte.
pub const CAMADA_VISTA: &str = "CORTE-VISTA";
/// Camada dos trechos tapados (tracejada), só quando as ocultas estão ligadas.
pub const CAMADA_OCULTA: &str = "CORTE-OCULTA";
/// Camada do contorno cortado (grosso).
pub const CAMADA_CORTADO: &str = "CORTE-CORTADO";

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
    /// um aviso `LimiteDeEntidades`; a ordem de corte é o cortado, depois as visíveis e por último as ocultas.
    pub max_entidades: usize,
    /// Cota do piso (mm), de onde a vertical do corte vertical conta (como o piso do nível no `cad2d`). Só vale no
    /// corte vertical; no horizontal (planta) não entra. Padrão 0.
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

        // Teto de entidades: cortado, depois visíveis, depois ocultas.
        let total = cortado.len() + visiveis.len() + ocultas.len();
        let mut restam = opcoes.max_entidades;
        for (camada, grupo) in [
            (CAMADA_CORTADO, &cortado),
            (CAMADA_VISTA, &visiveis),
            (CAMADA_OCULTA, &ocultas),
        ] {
            let k = grupo.len().min(restam);
            for t in &grupo[..k] {
                linha(&mut documento, camada, t[0], t[1]);
            }
            restam -= k;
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
    const CAMADAS: [(&str, i32, &str, i32); 3] = [
        (CAMADA_VISTA, 7, "Continuous", 25),
        (CAMADA_OCULTA, 8, TRACEJADO, 13),
        (CAMADA_CORTADO, 7, "Continuous", 50),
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
